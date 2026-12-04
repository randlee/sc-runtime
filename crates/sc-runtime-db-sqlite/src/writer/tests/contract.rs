#![cfg(test)]

use super::rollback::controlled_batch;
use super::*;
use crate::writer::{batch::process_batch, stmt_cache::WriterStatementCache};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization, TransactionOperation};
use std::future::Future;

const FAILURE_GUARD: Duration = Duration::from_secs(1800);

#[derive(Default)]
struct Actions {
    begins: usize,
    savepoints: usize,
    inserts: usize,
    immediate: bool,
}

#[test]
fn batch_uses_one_immediate_transaction_and_never_replays_failed_members() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("members.sqlite");
    let target = SharedDbTarget::Path(path.clone());
    let mut connection = SqliteConnection::open(&path).unwrap();
    let mode: String = connection
        .query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "delete");
    connection
        .execute_batch("CREATE TABLE batch_members(id INTEGER PRIMARY KEY, marker INTEGER)")
        .unwrap();
    let peer = SqliteConnection::open(&path).unwrap();
    peer.busy_timeout(Duration::ZERO).unwrap();
    let observed = Arc::new(Mutex::new(Actions::default()));
    let events = Arc::clone(&observed);
    connection
        .authorizer(Some(move |context: AuthContext<'_>| {
            let mut events = events.lock().unwrap();
            match context.action {
                AuthAction::Transaction {
                    operation: TransactionOperation::Begin,
                } => events.begins += 1,
                AuthAction::Savepoint {
                    operation: TransactionOperation::Begin,
                    ..
                } => {
                    events.savepoints += 1;
                    if events.savepoints == 1 {
                        events.immediate = match peer.execute_batch("BEGIN IMMEDIATE") {
                            Err(rusqlite::Error::SqliteFailure(error, _))
                                if error.code == rusqlite::ErrorCode::DatabaseBusy =>
                            {
                                true
                            }
                            Ok(()) => {
                                let _ = peer.execute_batch("ROLLBACK");
                                false
                            }
                            Err(_) => false,
                        };
                        // Under this controlled rollback journal, IMMEDIATE blocks
                        // writers but permits readers; EXCLUSIVE would block both.
                        events.immediate &= peer
                            .query_row("SELECT count(*) FROM batch_members", [], |row| {
                                row.get::<_, i64>(0)
                            })
                            .is_ok();
                    }
                }
                AuthAction::Insert {
                    table_name: "batch_members",
                } => {
                    events.inserts += 1;
                    if events.inserts == 2 {
                        return Authorization::Deny;
                    }
                }
                _ => {}
            }
            Authorization::Allow
        }))
        .unwrap();
    let (batch, replies) = controlled_batch(&[(1, 10), (2, 20), (3, 30)]);
    process_batch(&target, &mut connection, &mut WriterStatementCache, batch);
    let mut results = Vec::new();
    for mut reply in replies {
        results.push(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning"),
        );
    }
    assert_eq!(results[0].as_ref().unwrap(), &1);
    assert!(results[1].is_err());
    assert!(
        results[1]
            .as_ref()
            .unwrap_err()
            .cause()
            .unwrap()
            .contains("not authorized")
    );
    assert_eq!(results[2].as_ref().unwrap(), &1);
    {
        let observed = observed.lock().unwrap();
        assert_eq!(observed.begins, 1);
        assert_eq!(observed.savepoints, 3);
        assert_eq!(
            observed.inserts, 3,
            "a denied prepare cannot be cached or replayed"
        );
        assert!(
            observed.immediate,
            "the outer transaction owns the write lock before any member writes"
        );
    }
    let ids = connection
        .prepare("SELECT id FROM batch_members ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(ids, [1, 3]);
}

#[test]
fn commit_failure_is_returned_to_all_successful_members() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("commit.sqlite");
    let target = SharedDbTarget::Path(path.clone());
    let mut connection = SqliteConnection::open(path).unwrap();
    connection
        .execute_batch("CREATE TABLE batch_members(id INTEGER PRIMARY KEY, marker INTEGER)")
        .unwrap();
    connection.commit_hook(Some(|| true)).unwrap();
    let (batch, replies) = controlled_batch(&[(1, 10), (2, 20), (3, 30)]);
    process_batch(&target, &mut connection, &mut WriterStatementCache, batch);
    let mut errors = Vec::new();
    for mut reply in replies {
        errors.push(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning")
                .unwrap_err(),
        );
    }
    for error in &errors {
        assert_eq!(error, &errors[0]);
        assert!(
            error
                .message()
                .contains("failed to commit sqlite writer batch transaction")
        );
    }
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM batch_members", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    connection.commit_hook(None::<fn() -> bool>).unwrap();
    let (batch, replies) = controlled_batch(&[(4, 40)]);
    process_batch(&target, &mut connection, &mut WriterStatementCache, batch);
    for mut reply in replies {
        assert_eq!(
            reply
                .try_recv()
                .expect("process_batch sent every reply before returning")
                .unwrap(),
            1
        );
    }
}

#[test]
fn writer_uses_256_slots_and_ten_second_deadlines() {
    let (_directory, path) = crate::test_rows::file();
    let database = crate::test_rows::open(path).unwrap();
    assert_eq!(database.writer.sender.as_ref().unwrap().max_capacity(), 256);
    assert_eq!(database.writer.write_op_deadline, Duration::from_secs(10));
}

fn controlled_writer() -> (SqliteWriter, tokio::sync::mpsc::Receiver<WriterMessage>) {
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    (
        SqliteWriter {
            sender: Some(sender),
            worker: None,
            observability: crate::test_rows::observability(),
            write_op_deadline: WRITE_OP_DEADLINE,
            shutdown_join_deadline: FAILURE_GUARD,
        },
        receiver,
    )
}

async fn assert_pending<F: Future>(future: &mut std::pin::Pin<Box<F>>) {
    std::future::poll_fn(|cx| {
        assert!(future.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn unadmitted_write_uses_the_ten_second_default_deadline() {
    let (writer, _receiver) = controlled_writer();
    writer
        .sender
        .as_ref()
        .unwrap()
        .try_send(queued_write())
        .unwrap();
    let mut call = Box::pin(writer.submit_async(WriteOp::Raw {
        sql: "SELECT 2".into(),
        params: vec![],
    }));
    assert_pending(&mut call).await;
    tokio::time::advance(Duration::from_secs(9)).await;
    assert_pending(&mut call).await;
    tokio::time::advance(Duration::from_secs(1)).await;
    let error = crate::error::storage_error(call.await.unwrap_err(), None, true);
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert!(error.retryable());
}

#[tokio::test(start_paused = true)]
async fn admitted_write_uses_the_ten_second_default_reply_deadline() {
    let (writer, mut receiver) = controlled_writer();
    let mut call = Box::pin(writer.submit_async(WriteOp::Raw {
        sql: "SELECT 2".into(),
        params: vec![],
    }));
    assert_pending(&mut call).await;
    let accepted = receiver.try_recv().unwrap();
    tokio::time::advance(Duration::from_secs(9)).await;
    assert_pending(&mut call).await;
    tokio::time::advance(Duration::from_secs(1)).await;
    let error = crate::error::storage_error(call.await.unwrap_err(), None, true);
    assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
    assert!(!error.retryable());
    drop(accepted);
}

#[tokio::test(start_paused = true)]
async fn transaction_admission_expiry_is_public_queue_full() {
    use sc_storage::{AtomicStorage, StorageError, TransactionMode, TransactionSpec};
    use std::sync::atomic::{AtomicBool, Ordering};
    let (_directory, path) = crate::test_rows::file();
    let database = crate::test_rows::open(path).unwrap();
    let queue = Arc::clone(&database.writer_queue);
    let (held, entered) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        queue.with_connection(|_| {
            held.send(()).unwrap();
            let _ = released.recv();
        })
    });
    entered.recv_timeout(FAILURE_GUARD).unwrap();
    let (blocked, contention) = std::sync::mpsc::channel();
    database.writer_queue.signal_next_contention(blocked);
    let spec = TransactionSpec::new("blocked_bridge", TransactionMode::ReadWrite);
    let mut first =
        Box::pin(database.transaction(&spec, |_| Box::pin(async { Ok::<(), StorageError>(()) })));
    assert_pending(&mut first).await;
    contention.recv_timeout(FAILURE_GUARD).unwrap();
    let sender = database
        .transaction_bridge
        .get()
        .unwrap()
        .as_ref()
        .unwrap()
        .sender
        .as_ref()
        .unwrap();
    for _ in 0..sender.max_capacity() {
        let (_, commands) = tokio::sync::mpsc::channel(1);
        let (ready, _) = tokio::sync::oneshot::channel();
        let (ready, _) = crate::reply::ReplySlot::channel(ready);
        sender
            .try_send(crate::transaction::Begin {
                commands,
                ready,
                aborted: Arc::new(AtomicBool::new(false)),
            })
            .ok()
            .unwrap();
    }
    assert_eq!(sender.capacity(), 0);
    let called = Arc::new(AtomicBool::new(false));
    let probe = Arc::clone(&called);
    let mut call = Box::pin(database.transaction(&spec, move |_| {
        probe.store(true, Ordering::SeqCst);
        Box::pin(async { Ok::<(), StorageError>(()) })
    }));
    assert_pending(&mut call).await;
    tokio::time::advance(Duration::from_secs(10)).await;
    let error = call.await.unwrap_err();
    assert_eq!(error.code(), "DBSQ.QUEUE_FULL");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
    assert!(error.retryable());
    assert!(!called.load(Ordering::SeqCst));
    drop(first);
    release.send(()).unwrap();
    holder.join().unwrap();
}
