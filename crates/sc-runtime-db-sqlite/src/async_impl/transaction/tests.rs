#![cfg(test)]
use super::*;
use crate::{
    constants::FAILURE_GUARD,
    test_rows::{self, Scalar, scalar},
};
use sc_storage::{Storage, TransactionMode as Mode};
use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
};
mod edges;

type Producer = Box<dyn for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, ()> + Send>;
struct Held {
    producer: Producer,
    entered: oneshot::Receiver<()>,
    release: oneshot::Sender<()>,
    dropped: Arc<AtomicBool>,
}
struct Probe(Arc<AtomicBool>);
impl Drop for Probe {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
fn held(write: bool) -> Held {
    let (entry, entered) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let dropped = Arc::new(AtomicBool::new(false));
    let probe = Arc::clone(&dropped);
    let mut signals = Some((entry, released));
    let producer: Producer = Box::new(move |tx| {
        let (entry, released) = signals.take().expect("SQLite runs producer once");
        let probe = Probe(Arc::clone(&probe));
        Box::pin(async move {
            let _probe = probe;
            if write {
                tx.write(&scalar(1, Some("inside"))).await?;
            } else {
                let _ = tx.read::<Scalar>(&[StorageValue::Integer(1)]).await?;
            }
            let _ = entry.send(());
            released.await.expect("release held producer");
            Ok(())
        })
    });
    Held {
        producer,
        entered,
        release,
        dropped,
    }
}
async fn bounded<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(FAILURE_GUARD, future)
        .await
        .expect("failure-only hang guard")
}
async fn entered<F: Future>(call: Pin<&mut F>, entry: oneshot::Receiver<()>) {
    tokio::select! {
        _ = call => panic!("transaction ended before its held producer entered"),
        result = entry => result.expect("producer entered"),
    }
}
async fn pending<F: Future>(mut call: Pin<&mut F>) {
    std::future::poll_fn(|cx| {
        assert!(call.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
}
async fn database(
    memory: bool,
    options: crate::SqliteOpenOptions,
) -> (tempfile::TempDir, SqliteDatabase) {
    let (dir, path) = test_rows::file();
    let path = if memory {
        std::path::Path::new(":memory:")
    } else {
        path.as_path()
    };
    let db = SqliteDatabase::open(path, options).await.unwrap();
    if memory {
        for sql in test_rows::SCHEMA
            .split(';')
            .filter(|sql| !sql.trim().is_empty())
        {
            super::super::submit::write(
                &db.core.writer,
                WriteOp::Raw {
                    sql: sql.into(),
                    params: vec![],
                },
            )
            .await
            .unwrap();
        }
    }
    (dir, db)
}
fn options() -> crate::SqliteOpenOptions {
    crate::SqliteOpenOptions {
        write_deadline: FAILURE_GUARD,
        drain_budget: std::time::Duration::ZERO,
        read_deadline: FAILURE_GUARD,
        reader_count: 1,
        ..Default::default()
    }
}

#[tokio::test]
async fn cancelling_a_producer_rolls_back_and_frees_the_writer() {
    bounded(async {
        for memory in [false, true] {
            let (_dir, db) = database(memory, options()).await;
            let Held {
                producer,
                entered: entry,
                dropped,
                release: _release,
            } = held(true);
            let spec = TransactionSpec::new("cancel", Mode::ReadWrite);
            let mut call = Box::pin(db.transaction(&spec, producer));
            entered(call.as_mut(), entry).await;
            drop(call);
            assert!(dropped.load(Ordering::SeqCst));
            db.write(&scalar(2, Some("after"))).await.unwrap();
            assert_eq!(
                Storage::<Scalar>::read_all(&db).await.unwrap(),
                [scalar(2, Some("after"))]
            );
        }
    })
    .await;
}

#[tokio::test]
async fn controlled_deadline_drops_the_producer_and_marks_retry_unsafe() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        let Held {
            producer,
            entered: entry,
            release: _release,
            dropped,
        } = held(true);
        let (expire, expired) = oneshot::channel();
        let spec = TransactionSpec::new("deadline", Mode::ReadWrite);
        let mut call = Box::pin(writer_transaction(
            &db.core,
            &spec,
            producer,
            std::future::pending::<()>(),
            || async {
                expired.await.unwrap();
            },
        ));
        entered(call.as_mut(), entry).await;
        expire.send(()).unwrap();
        let error = call.await.unwrap_err();
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        assert!(!error.retryable());
        assert_eq!(
            error.recovery(),
            crate::constants::RECOVERY_DEADLINE_EXCEEDED
        );
        assert!(dropped.load(Ordering::SeqCst));
        db.write(&scalar(2, Some("after"))).await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(2, Some("after"))]
        );
    })
    .await;
}

#[tokio::test]
async fn a_second_producer_times_out_while_the_first_keeps_its_transaction() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        let (entry_sender, entry) = oneshot::channel();
        let (release, release_receiver) = oneshot::channel();
        let mut signals = Some((entry_sender, release_receiver));
        let spec = TransactionSpec::new("first", Mode::ReadWrite);
        let mut first = Box::pin(db.transaction(&spec, move |tx| {
            let (entry, released) = signals.take().unwrap();
            Box::pin(async move {
                assert!(
                    tx.read::<Scalar>(&[StorageValue::Integer(1)])
                        .await?
                        .is_none()
                );
                assert!(
                    tx.read::<Scalar>(&[StorageValue::Integer(2)])
                        .await?
                        .is_none()
                );
                entry.send(()).unwrap();
                released.await.unwrap();
                tx.insert(&scalar(1, Some("inside"))).await
            })
        }));
        entered(first.as_mut(), entry).await;
        let (expire, expired) = oneshot::channel();
        let called = Arc::new(AtomicBool::new(false));
        let probe = Arc::clone(&called);
        let mut second = Box::pin(writer_transaction(
            &db.core,
            &spec,
            move |tx| {
                probe.store(true, Ordering::SeqCst);
                Box::pin(async move {
                    let first = tx.read::<Scalar>(&[StorageValue::Integer(1)]).await?;
                    let _second = tx.read::<Scalar>(&[StorageValue::Integer(2)]).await?;
                    if first.is_none() {
                        tx.insert(&scalar(2, Some("second"))).await?;
                    }
                    Ok(())
                })
            },
            std::future::pending::<()>(),
            || async {
                expired.await.unwrap();
            },
        ));
        pending(second.as_mut()).await;
        assert_eq!(*db.core.writer.queued.lock(), 1);
        expire.send(()).unwrap();
        assert_eq!(second.await.unwrap_err().kind(), StorageErrorKind::Timeout);
        assert!(!called.load(Ordering::SeqCst));
        release.send(()).unwrap();
        first.await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read_all(&db).await.unwrap(),
            [scalar(1, Some("inside"))]
        );
    })
    .await;
}

#[tokio::test]
async fn queued_write_commits_before_the_next_held_begin() {
    bounded(async {
        let mut config = options();
        config.drain_budget = std::time::Duration::MAX;
        let (_dir, db) = database(false, config).await;
        let Held {
            producer,
            entered: entry,
            release,
            ..
        } = held(true);
        let spec = TransactionSpec::new("batch order", Mode::ReadWrite);
        let mut first = Box::pin(db.transaction(&spec, producer));
        entered(first.as_mut(), entry).await;
        let row = scalar(2, Some("between"));
        let mut write = Box::pin(db.write(&row));
        pending(write.as_mut()).await;
        let Held {
            producer,
            entered: entry,
            release: release_second,
            ..
        } = held(false);
        let mut second = Box::pin(db.transaction(&spec, producer));
        pending(second.as_mut()).await;
        assert_eq!(*db.core.writer.queued.lock(), 2);
        release.send(()).unwrap();
        first.await.unwrap();
        entered(second.as_mut(), entry).await;
        write.await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read(&db, &[StorageValue::Integer(2)])
                .await
                .unwrap(),
            Some(row)
        );
        release_second.send(()).unwrap();
        second.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn memory_read_only_transaction_keeps_writes_in_the_writer_queue() {
    bounded(async {
        let (_dir, db) = database(true, options()).await;
        let Held {
            producer,
            entered: entry,
            release,
            ..
        } = held(false);
        let spec = TransactionSpec::new("memory snapshot", Mode::ReadOnly);
        let mut read = Box::pin(db.transaction(&spec, producer));
        entered(read.as_mut(), entry).await;
        let row = scalar(2, Some("after"));
        let mut write = Box::pin(db.write(&row));
        pending(write.as_mut()).await;
        assert_eq!(*db.core.writer.queued.lock(), 1);
        release.send(()).unwrap();
        read.await.unwrap();
        write.await.unwrap();
        assert_eq!(Storage::<Scalar>::read_all(&db).await.unwrap(), [row]);
    })
    .await;
}

#[tokio::test]
async fn file_read_only_transaction_keeps_one_snapshot_while_writer_commits() {
    bounded(async {
        let (_dir, db) = database(false, options()).await;
        db.write(&scalar(1, Some("before"))).await.unwrap();
        let (entry, entry_rx) = oneshot::channel();
        let (release, release_rx) = oneshot::channel();
        let mut signals = Some((entry, release_rx));
        let spec = TransactionSpec::new("file snapshot", Mode::ReadOnly);
        let mut snapshot = Box::pin(db.transaction(&spec, move |tx| {
            let (entry, released) = signals.take().unwrap();
            Box::pin(async move {
                let before = tx.read::<Scalar>(&[StorageValue::Integer(1)]).await?;
                entry.send(()).unwrap();
                released.await.unwrap();
                let after = tx.read::<Scalar>(&[StorageValue::Integer(1)]).await?;
                Ok((before, after))
            })
        }));
        entered(snapshot.as_mut(), entry_rx).await;
        db.write(&scalar(1, Some("committed"))).await.unwrap();
        let mut queued_read = Box::pin(Storage::<Scalar>::read_all(&db));
        pending(queued_read.as_mut()).await;
        release.send(()).unwrap();
        let (before, after) = snapshot.await.unwrap();
        assert_eq!(before, Some(scalar(1, Some("before"))));
        assert_eq!(before, after);
        assert_eq!(queued_read.await.unwrap(), [scalar(1, Some("committed"))]);
    })
    .await;
}

#[tokio::test]
async fn read_only_deadline_drops_its_producer_and_releases_its_worker() {
    bounded(async {
        for memory in [false, true] {
            let (_dir, db) = database(memory, options()).await;
            let Held {
                producer,
                entered: entry,
                release: _release,
                dropped,
            } = held(false);
            let (expire, expired) = oneshot::channel();
            let spec = TransactionSpec::new("read deadline", Mode::ReadOnly);
            let mut call = Box::pin(read_with_expiry(&db.core, &spec, producer, async {
                expired.await.unwrap();
            }));
            entered(call.as_mut(), entry).await;
            expire.send(()).unwrap();
            assert_eq!(call.await.unwrap_err().kind(), StorageErrorKind::Timeout);
            assert!(dropped.load(Ordering::SeqCst));
            db.write(&scalar(2, Some("after"))).await.unwrap();
            assert_eq!(
                Storage::<Scalar>::read_all(&db).await.unwrap(),
                [scalar(2, Some("after"))]
            );
        }
    })
    .await;
}
