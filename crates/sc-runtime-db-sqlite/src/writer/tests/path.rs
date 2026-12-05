#![cfg(test)]
use super::*;
fn queued(
    op: WriteOp,
) -> (
    QueuedWrite,
    tokio::sync::oneshot::Receiver<Result<u64, StorageError>>,
) {
    let (reply, receiver) = tokio::sync::oneshot::channel();
    (
        QueuedWrite {
            op: Box::new(op),
            reply: ReplyTx::Async(reply),
            timing: WriteTiming::new(),
        },
        receiver,
    )
}
fn raw(sql: &str) -> WriteOp {
    WriteOp::Raw {
        sql: sql.into(),
        params: vec![],
    }
}
fn target() -> SharedDbTarget {
    SharedDbTarget::InMemory {
        uri: "native-batch-proof".into(),
    }
}
#[test]
fn batch_savepoints_rollback_only_the_failed_statement_and_its_trigger() {
    let _guard = HangGuard::new();
    let mut connection = rusqlite::Connection::open_in_memory().unwrap();
    connection.execute_batch("CREATE TABLE item(id INTEGER PRIMARY KEY, value TEXT NOT NULL); CREATE TABLE audit(id INTEGER); CREATE TRIGGER attempted BEFORE INSERT ON item BEGIN INSERT INTO audit VALUES(new.id); END").unwrap();
    let (first, one) = queued(raw("INSERT INTO item VALUES(1,'keep')"));
    let (bad, two) = queued(raw("INSERT INTO item VALUES(2,NULL)"));
    let (third, three) = queued(raw("INSERT INTO item VALUES(3,'keep')"));
    batch::process_batch(&target(), &mut connection, vec![first, bad, third]);
    assert_eq!(one.blocking_recv().unwrap().unwrap(), 1);
    assert_eq!(
        two.blocking_recv().unwrap().unwrap_err().kind(),
        sc_storage::StorageErrorKind::Constraint
    );
    assert_eq!(three.blocking_recv().unwrap().unwrap(), 1);
    for table in ["item", "audit"] {
        assert_eq!(
            connection
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
#[test]
fn failed_outer_commit_reaches_every_successful_batch_caller() {
    let _guard = HangGuard::new();
    let mut connection = rusqlite::Connection::open_in_memory().unwrap();
    connection.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE parent(id INTEGER PRIMARY KEY); CREATE TABLE child(id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)").unwrap();
    let (first, one) = queued(raw("INSERT INTO child VALUES(1)"));
    let (second, two) = queued(raw("INSERT INTO child VALUES(2)"));
    batch::process_batch(&target(), &mut connection, vec![first, second]);
    for reply in [one, two] {
        let error = reply.blocking_recv().unwrap().unwrap_err();
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
        assert_eq!(error.code(), crate::constants::CODE_SQLITE);
        assert!(!error.retryable());
        let source = std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<rusqlite::Error>()
            .unwrap();
        assert_eq!(
            source.sqlite_error().unwrap().extended_code,
            rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
        );
    }
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM child", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn panic_replies_are_typed_and_shutdown_drains_queued_work_and_joins() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let _guard = HangGuard::new();
    let dir = tempfile::tempdir().unwrap();
    let target = Arc::new(SharedDbTarget::Path(dir.path().join("shutdown.sqlite")));
    let queue = Arc::new(SerialWriterQueue::open(&target).unwrap());
    queue
        .with_connection(|c| c.execute_batch("CREATE TABLE item(id INTEGER PRIMARY KEY)"))
        .unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(4);
    let mut replies = Vec::new();
    for op in [
        raw("INSERT INTO item VALUES(1)"),
        WriteOp::Panic,
        raw("INSERT INTO item VALUES(2)"),
    ] {
        let (queued, reply) = queued(op);
        sender
            .try_send(WriterMessage::Submit {
                op: queued.op,
                reply: queued.reply,
                timing: queued.timing,
            })
            .unwrap();
        replies.push(reply);
    }
    sender.try_send(WriterMessage::Shutdown).unwrap();
    let exited = Arc::new(AtomicBool::new(false));
    let observed_exit = Arc::clone(&exited);
    let worker_queue = Arc::clone(&queue);
    let worker_observer = crate::test_rows::observability();
    let worker = thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        writer_loop(
            target,
            worker_queue,
            receiver,
            worker_observer,
            runtime,
            Duration::ZERO,
        );
        observed_exit.store(true, Ordering::Release);
    });
    let writer = SqliteWriter {
        sender: Some(sender),
        worker: Some(worker),
        observability: crate::test_rows::observability(),
        write_op_deadline: crate::test_util::HANG_GUARD,
        shutdown_join_deadline: crate::test_util::HANG_GUARD,
    };
    drop(writer);
    assert!(
        exited.load(Ordering::Acquire),
        "writer drop joined its worker"
    );
    let mut replies = replies.into_iter();
    assert_eq!(replies.next().unwrap().blocking_recv().unwrap().unwrap(), 1);
    let error = replies
        .next()
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap_err();
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Unavailable);
    assert_eq!(error.code(), crate::constants::CODE_SQLITE);
    assert!(!error.retryable());
    assert_eq!(replies.next().unwrap().blocking_recv().unwrap().unwrap(), 1);
    assert_eq!(
        queue
            .with_connection(
                |c| c.query_row("SELECT COUNT(*) FROM item", [], |r| r.get::<_, i64>(0))
            )
            .unwrap(),
        2
    );
}
#[tokio::test(start_paused = true)]
async fn admitted_write_reply_expiry_is_not_safe_to_retry() {
    let _guard = HangGuard::new();
    let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
    let writer = SqliteWriter {
        sender: Some(sender),
        worker: None,
        observability: crate::test_rows::observability(),
        write_op_deadline: Duration::from_secs(1),
        shutdown_join_deadline: crate::test_util::HANG_GUARD,
    };
    let mut call = Box::pin(writer.submit_async(raw("INSERT INTO item VALUES(1)")));
    poll_pending(call.as_mut()).await;
    let accepted = receiver
        .try_recv()
        .expect("operation was admitted before expiry");
    tokio::time::advance(Duration::from_secs(1)).await;
    let error = call.await.unwrap_err();
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert_eq!(error.code(), crate::constants::CODE_DEADLINE_EXCEEDED);
    assert!(!error.retryable());
    drop(accepted);
}
