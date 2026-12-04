#![cfg(test)]
use super::*;
use crate::test_rows::{self, Scalar, scalar};
use sc_storage::{Storage, StorageErrorKind, TransactionMode as Mode};
use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::Poll,
};
const FAILURE_GUARD: std::time::Duration = std::time::Duration::from_secs(1800);
mod edges;
mod rollback;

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

#[tokio::test]
async fn successful_race_does_not_construct_an_error() {
    let value = race(std::future::ready(7), std::future::pending(), || {
        panic!("the success path must not invoke the error factory")
    })
    .await
    .unwrap();
    assert_eq!(value, 7);
}

#[test]
fn native_retryability_follows_the_public_code() {
    for native in [
        SqliteWriterError::QueueFull,
        SqliteWriterError::DeadlineExceeded,
        SqliteWriterError::ChannelClosed,
    ] {
        let error = native_error(native);
        assert_eq!(error.retryable(), error.code() == "DBSQ.QUEUE_FULL");
    }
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
async fn database(memory: bool) -> (tempfile::TempDir, SqliteDatabase) {
    let (dir, path) = test_rows::file();
    let mut config = crate::SharedReadPoolConfig::default();
    config.pool.pool_size = std::num::NonZeroUsize::new(1).unwrap();
    config.pool.max_quarantined = config.pool.pool_size;
    let db = if memory {
        SqliteDatabase::open_in_memory_with_reader_lanes(test_rows::observability(), config)
            .unwrap()
    } else {
        SqliteDatabase::new(path, test_rows::observability(), config).unwrap()
    };
    if memory {
        for sql in test_rows::SCHEMA
            .split(';')
            .filter(|s| !s.trim().is_empty())
        {
            db.writer
                .submit_async(WriteOp::Raw {
                    sql: sql.into(),
                    params: vec![],
                })
                .await
                .unwrap();
        }
    }
    (dir, db)
}
async fn writer_waiting(db: &SharedDb) -> tokio::task::JoinHandle<()> {
    let (signal, waiting) = std::sync::mpsc::channel();
    db.writer_queue.signal_next_contention(signal);
    tokio::task::spawn_blocking(move || waiting.recv().unwrap())
}

#[tokio::test]
async fn cancelling_a_producer_rolls_back_and_frees_the_writer() {
    bounded(async {
        for memory in [false, true] {
            let (_dir, db) = database(memory).await;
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
        let (_dir, db) = database(false).await;
        let Held {
            producer,
            entered: entry,
            release: _release,
            dropped,
        } = held(true);
        let (expire, expired) = oneshot::channel();
        let spec = TransactionSpec::new("deadline", Mode::ReadWrite);
        let mut call = Box::pin(writer_transaction(
            &db,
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
        let (_dir, db) = database(false).await;
        let Held {
            producer,
            entered: entry,
            release,
            ..
        } = held(true);
        let spec = TransactionSpec::new("serialized", Mode::ReadWrite);
        let mut first = Box::pin(writer_transaction(
            &db,
            &spec,
            producer,
            std::future::pending(),
            std::future::pending::<()>,
        ));
        entered(first.as_mut(), entry).await;
        let (expire, expired) = oneshot::channel();
        let mut second = Box::pin(writer_transaction(
            &db,
            &spec,
            |tx| Box::pin(async move { tx.write(&scalar(2, Some("second"))).await }),
            std::future::pending(),
            || async {
                expired.await.unwrap();
            },
        ));
        pending(second.as_mut()).await;
        expire.send(()).unwrap();
        assert_eq!(second.await.unwrap_err().kind(), StorageErrorKind::Timeout);
        pending(first.as_mut()).await;
        release.send(()).unwrap();
        first.await.unwrap();
        assert_eq!(
            db.read(&[StorageValue::Integer(1)]).await.unwrap(),
            Some(scalar(1, Some("inside")))
        );
        let second_row: Option<Scalar> = db.read(&[StorageValue::Integer(2)]).await.unwrap();
        assert_eq!(second_row, None);
    })
    .await;
}

#[tokio::test]
async fn acknowledged_write_is_visible_to_a_later_transaction() {
    bounded(async {
        let (_dir, db) = database(false).await;
        let row = scalar(1, Some("acknowledged"));
        db.write(&row).await.unwrap();
        let value = db
            .transaction(&TransactionSpec::new("after ack", Mode::ReadWrite), |tx| {
                Box::pin(async { tx.read::<Scalar>(&[StorageValue::Integer(1)]).await })
            })
            .await
            .unwrap();
        assert_eq!(value, Some(row));
    })
    .await;
}

#[tokio::test]
async fn write_submitted_during_transaction_commits_after_it_ends() {
    bounded(async {
        let (_dir, db) = database(false).await;
        let Held {
            producer,
            entered: entry,
            release,
            ..
        } = held(true);
        let spec = TransactionSpec::new("held writer", Mode::ReadWrite);
        let mut first = Box::pin(db.transaction(&spec, producer));
        entered(first.as_mut(), entry).await;
        let waiting = writer_waiting(&db).await;
        let row = scalar(2, Some("after"));
        let mut write = Box::pin(db.write(&row));
        pending(write.as_mut()).await;
        waiting.await.unwrap();
        pending(write.as_mut()).await;
        release.send(()).unwrap();
        first.await.unwrap();
        write.await.unwrap();
        assert_eq!(
            Storage::<Scalar>::read(&db, &[StorageValue::Integer(2)])
                .await
                .unwrap(),
            Some(row)
        );
    })
    .await;
}

#[tokio::test]
async fn memory_read_only_transaction_keeps_writes_in_the_writer_queue() {
    bounded(async {
        let (_dir, db) = database(true).await;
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
        let waiting = writer_waiting(&db).await;
        let mut write = Box::pin(db.write(&row));
        pending(write.as_mut()).await;
        waiting.await.unwrap();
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
        let (_dir, db) = database(false).await;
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
            let (_dir, db) = database(memory).await;
            let Held {
                producer,
                entered: entry,
                release: _release,
                dropped,
            } = held(false);
            let (expire, expired) = oneshot::channel();
            let spec = TransactionSpec::new("read deadline", Mode::ReadOnly);
            let mut call = Box::pin(read_with_expiry(&db, &spec, producer, async {
                expired.await.unwrap();
            }));
            entered(call.as_mut(), entry).await;
            expire.send(()).unwrap();
            let error = call.await.unwrap_err();
            assert_eq!(error.kind(), StorageErrorKind::Timeout);
            assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
            assert!(!error.retryable());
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
async fn bridge_is_lazy_shared_and_does_not_keep_its_owner_alive() {
    bounded(async {
        let (_dir, db) = database(false).await;
        assert!(db.transaction_bridge.get().is_none());
        db.write(&scalar(1, Some("ordinary"))).await.unwrap();
        assert!(db.transaction_bridge.get().is_none());
        let other = db.clone();
        let owner = Arc::downgrade(&db.transaction_bridge);
        let spec = TransactionSpec::new("one bridge", Mode::ReadWrite);
        db.transaction(&spec, |_| Box::pin(async { Ok(()) }))
            .await
            .unwrap();
        let first = db.transaction_bridge.get().unwrap().as_ref().unwrap() as *const _;
        other
            .transaction(&spec, |_| Box::pin(async { Ok(()) }))
            .await
            .unwrap();
        let second = other.transaction_bridge.get().unwrap().as_ref().unwrap() as *const _;
        assert_eq!(first, second);
        drop(other);
        assert!(owner.upgrade().is_some());
        drop(db);
        assert!(
            owner.upgrade().is_none(),
            "the native database view must not own its bridge"
        );
    })
    .await;
}

#[tokio::test]
async fn closed_error_recovery_names_public_constructor() {
    let (begin, ready, _, mut driver) = super::begin(1);
    drop(begin);
    drop(ready);
    let error = driver
        .finish(true)
        .await
        .expect_err("native receiver is closed");
    assert_eq!(error.code(), "DBSQ.CHANNEL_CLOSED");
    assert!(error.recovery().contains("SharedDb::new"));
    assert!(!error.recovery().contains("SqliteWriter::open"));
}
