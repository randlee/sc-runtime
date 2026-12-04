#![cfg(test)]
use super::*;
use crate::{
    async_impl::SqliteDatabase,
    constants::FAILURE_GUARD,
    test_rows::{Composite, file},
};
use sc_storage::Storage;
use std::{future::Future, task::Poll};

struct Hold {
    release: Option<std::sync::mpsc::Sender<()>>,
    _receiver: oneshot::Receiver<Result<(), SqliteWriterError>>,
    _waiting: crate::reply::Waiting,
}
impl Drop for Hold {
    fn drop(&mut self) {
        self.release.take();
    }
}
fn queued_hold(writer: &Writer) -> (Hold, oneshot::Receiver<()>) {
    let (release, released) = std::sync::mpsc::channel();
    let (entered, entry) = oneshot::channel();
    let (sender, _receiver) = oneshot::channel();
    let (reply, waiting) = ReplySlot::channel(Sender::Async(sender));
    let job = Job::transaction(
        move |connection| {
            connection.execute("CREATE TABLE IF NOT EXISTS hold_probe(n INTEGER)", &[])?;
            let _ = entered.send(());
            crate::constants::await_test_release(&released, "held worker release");
            Ok(())
        },
        reply,
    );
    {
        let mut count = writer.queued.lock();
        writer.sender().unwrap().try_send(job).unwrap();
        writer.queued.accept(&mut count);
    }
    (
        Hold {
            release: Some(release),
            _receiver,
            _waiting: waiting,
        },
        entry,
    )
}
async fn hold(writer: &Writer) -> Hold {
    let (held, entry) = queued_hold(writer);
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, entry)
        .await
        .expect("timed out waiting for entry")
        .unwrap();
    held
}
async fn pending(mut future: std::pin::Pin<&mut impl Future>) {
    std::future::poll_fn(|cx| {
        assert!(future.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
}
async fn database() -> (tempfile::TempDir, SqliteDatabase) {
    let (dir, path) = file();
    let db = SqliteDatabase::open(
        path,
        crate::SqliteOpenOptions {
            channel_capacity: 1,
            write_deadline: FAILURE_GUARD,
            read_deadline: FAILURE_GUARD,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (dir, db)
}
fn row(n: i64) -> Composite {
    Composite {
        tenant: "a".into(),
        n,
        value: "typed".into(),
    }
}
async fn barrier(writer: &Writer) {
    write(
        writer,
        WriteOp::Raw {
            sql: "CREATE TABLE IF NOT EXISTS barrier(n INTEGER)".into(),
            params: vec![],
        },
    )
    .await
    .unwrap();
}
#[tokio::test]
async fn full_async_queue_waits_for_capacity_without_blocking_the_runtime() {
    let (_dir, db) = database().await;
    let held = hold(&db.core.writer).await;
    let one = row(1);
    let two = row(2);
    let mut first = Box::pin(db.write(&one));
    pending(first.as_mut()).await;
    let mut second = Box::pin(db.write(&two));
    pending(second.as_mut()).await;
    assert_eq!(db.core.writer.sender().unwrap().capacity(), 0);
    drop(held);
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, first)
        .await
        .expect("timed out waiting for first write")
        .unwrap();
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, second)
        .await
        .expect("timed out waiting for second write")
        .unwrap();
    assert_eq!(Storage::<Composite>::read_all(&db).await.unwrap().len(), 2);
}
#[tokio::test]
async fn controlled_admission_expiry_returns_retryable_queue_timeout() {
    let (_dir, db) = database().await;
    let held = hold(&db.core.writer).await;
    let one = row(1);
    let mut first = Box::pin(db.write(&one));
    pending(first.as_mut()).await;
    let (expire, expired) = oneshot::channel();
    let mut call = Box::pin(write_with_deadlines(
        &db.core.writer,
        WriteOp::write(&row(2)).unwrap(),
        async {
            let _ = expired.await;
        },
        std::future::pending::<()>,
    ));
    pending(call.as_mut()).await;
    expire.send(()).unwrap();
    let error = crate::core::storage_error(call.await.unwrap_err());
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert!(error.retryable());
    drop(first);
    drop(held);
    barrier(&db.core.writer).await;
    assert!(
        Storage::<Composite>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
}
#[tokio::test]
async fn reply_budget_starts_after_admission_and_abandoned_work_is_discarded() {
    let (_dir, db) = database().await;
    let first = hold(&db.core.writer).await;
    let (second, entered) = queued_hold(&db.core.writer);
    let (expire, expired) = oneshot::channel();
    let (reply_started, mut started) = oneshot::channel();
    let mut call = Box::pin(write_with_deadlines(
        &db.core.writer,
        WriteOp::write(&row(2)).unwrap(),
        std::future::pending::<()>(),
        || {
            let _ = reply_started.send(());
            async {
                let _ = expired.await;
            }
        },
    ));
    pending(call.as_mut()).await;
    assert!(matches!(
        started.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));
    drop(first);
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, entered)
        .await
        .expect("timed out waiting for entered")
        .unwrap();
    pending(call.as_mut()).await;
    tokio::time::timeout(crate::constants::HANDOFF_GUARD, started)
        .await
        .expect("timed out waiting for reply wait to start")
        .unwrap();
    // The second hold owns the actor: the newly admitted row cannot execute.
    pending(call.as_mut()).await;
    expire.send(()).unwrap();
    let error = crate::core::storage_error(call.await.unwrap_err());
    assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
    assert!(error.retryable());
    assert!(error.recovery().contains("may already be committed"));
    drop(second);
    barrier(&db.core.writer).await;
    assert!(
        Storage::<Composite>::read_all(&db)
            .await
            .unwrap()
            .is_empty()
    );
}
#[tokio::test]
async fn writer_panic_closes_waiting_typed_callers_and_future_writes() {
    let (_dir, db) = database().await;
    let held = hold(&db.core.writer).await;
    let (sender, receiver) = oneshot::channel();
    let (reply, _waiting) = ReplySlot::<()>::channel(Sender::Async(sender));
    // Bypass the user-body isolation to exercise a fatal actor failure.
    let job = Job::Transaction(Box::new(move |_| {
        let _reply = reply;
        panic!("controlled actor infrastructure panic")
    }));
    {
        let mut count = db.core.writer.queued.lock();
        db.core.writer.sender().unwrap().try_send(job).unwrap();
        db.core.writer.queued.accept(&mut count);
    }
    let value = row(9);
    let mut call = Box::pin(db.write(&value));
    pending(call.as_mut()).await;
    drop(held);
    let _ = tokio::time::timeout(crate::constants::HANDOFF_GUARD, receiver)
        .await
        .expect("timed out waiting for panic job reply");
    let error = tokio::time::timeout(crate::constants::HANDOFF_GUARD, call)
        .await
        .expect("timed out waiting for typed caller after panic")
        .unwrap_err();
    assert_eq!(error.code(), "DBSQ.CHANNEL_CLOSED");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Closed);
    assert_eq!(
        db.write(&row(10)).await.unwrap_err().code(),
        "DBSQ.CHANNEL_CLOSED"
    );
}

// This test drives only timer/oneshot logic; it performs no native I/O.
#[tokio::test(start_paused = true)]
async fn production_expiry_waits_for_its_budget_then_times_out() {
    let (_sender, receiver) = oneshot::channel::<()>();
    let mut call = Box::pin(wait(
        receiver,
        std::time::Duration::from_secs(10),
        SqliteWriterError::DeadlineExceeded,
    ));
    pending(call.as_mut()).await;
    tokio::time::advance(std::time::Duration::from_secs(9)).await;
    pending(call.as_mut()).await;
    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    assert!(matches!(
        call.await,
        Err(SqliteWriterError::DeadlineExceeded)
    ));
}

#[tokio::test]
async fn reserved_send_after_receiver_drop_reports_closed_before_waiting() {
    let (sender, receiver) = mpsc::channel(1);
    let permit = sender.reserve().await.unwrap();
    drop(receiver);
    let result = send_reserved(&sender, permit, ());
    assert!(matches!(result, Err(SqliteWriterError::ChannelClosed)));
}

#[tokio::test]
async fn configured_read_deadline_expires_on_held_file_and_memory_workers() {
    assert_eq!(
        crate::SqliteOpenOptions::default().read_deadline,
        Duration::from_secs(10)
    );
    for memory in [false, true] {
        let (_dir, path) = file();
        let target = if memory {
            std::path::Path::new(":memory:")
        } else {
            path.as_path()
        };
        let db = SqliteDatabase::open(
            target,
            crate::SqliteOpenOptions {
                channel_capacity: 1,
                reader_count: 1,
                read_deadline: Duration::ZERO,
                ..crate::test_rows::options()
            },
        )
        .await
        .unwrap();
        assert_eq!(db.core.read_deadline, Duration::ZERO);
        if memory {
            write(&db.core.writer, WriteOp::Raw {
                sql: "CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))".into(),
                params: vec![],
            }).await.unwrap();
        }
        let (release, released) = std::sync::mpsc::channel::<()>();
        let writer_hold = if memory {
            Some(hold(&db.core.writer).await)
        } else {
            let (ready, entered) = oneshot::channel();
            db.core
                .readers
                .as_ref()
                .unwrap()
                .sender()
                .unwrap()
                .send(ReadWork::Hold(Box::new(move |_| {
                    ready.send(()).unwrap();
                    crate::constants::await_test_release(&released, "held worker release");
                })))
                .await
                .unwrap();
            tokio::time::timeout(crate::constants::HANDOFF_GUARD, entered)
                .await
                .expect("timed out waiting for entered")
                .unwrap();
            None
        };
        let error = tokio::time::timeout(
            crate::constants::HANDOFF_GUARD,
            Storage::<Composite>::read_all(&db),
        )
        .await
        .expect("timed out waiting for expired read result")
        .unwrap_err();
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
        let capacity = match &db.core.readers {
            Some(pool) => pool.sender().unwrap().capacity(),
            None => db.core.writer.sender().unwrap().capacity(),
        };
        assert_eq!(
            capacity, 0,
            "the read was admitted before its reply expired"
        );
        drop(release);
        drop(writer_hold);
    }
}
