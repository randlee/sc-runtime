#![cfg(all(test, feature = "blocking"))]
use super::*;
use std::sync::{Arc, mpsc};

type JobReply = mpsc::Receiver<Result<u64, SqliteWriterError>>;

#[test]
fn already_queued_execute_jobs_are_drained_after_the_window_expires() {
    let (sender, mut jobs) = tokio::sync::mpsc::channel(2);
    let mut replies = Vec::new();
    let mut execute = || {
        let (reply, receiver) = mpsc::sync_channel(1);
        replies.push(receiver);
        Job::Execute(ExecuteWork {
            op: WriteOp::Raw {
                sql: "SELECT 1".into(),
                params: vec![],
            },
            reply: ReplySlot::new(reply),
        })
    };
    let mut batch = vec![execute()];
    for _ in 0..2 {
        sender.try_send(execute()).expect("prequeue execute");
    }
    drop(sender);
    let queued = TestQueue::default();
    *queued.lock() = 2;
    assert!(collect_batch(&mut jobs, &mut batch, Duration::ZERO, &queued).is_none());
    assert_eq!(batch.len(), 3);
    assert_eq!(*queued.lock(), 0);
}

#[test]
fn leading_transaction_has_its_own_outer_commit() {
    assert_transaction_isolated(true);
}

#[test]
fn trailing_transaction_has_its_own_outer_commit() {
    assert_transaction_isolated(false);
}

fn assert_transaction_isolated(transaction_first: bool) {
    let (_directory, path, connection) = database();
    let (jobs, transaction_result, execute_result) = prequeued_requests(transaction_first);
    run_writer(connection, jobs);
    assert_eq!(
        transaction_result
            .try_recv()
            .expect("transaction reply")
            .expect("isolated transaction commits"),
        1,
    );
    let error = execute_result
        .try_recv()
        .expect("execute reply")
        .expect_err("deferred constraint fails at commit");
    assert!(
        matches!(error, SqliteWriterError::Commit { .. }),
        "{error:?}"
    );
    let reader = Connection::open(path).expect("reader connection");
    assert_eq!(
        reader
            .query_row("SELECT id FROM transaction_rows", [], |row| row
                .get::<_, i64>(0))
            .expect("committed transaction row"),
        1,
    );
    assert_eq!(
        reader
            .query_row("SELECT COUNT(*) FROM child", [], |row| row.get::<_, i64>(0))
            .expect("rolled-back execute"),
        0,
    );
}

fn database() -> (tempfile::TempDir, std::path::PathBuf, Connection) {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("batch-isolation.sqlite");
    let connection = Connection::open(&path).expect("writer connection");
    configure_connection(&connection).expect("open policy");
    connection
        .execute_batch(
            "CREATE TABLE parent (id INTEGER PRIMARY KEY);
         CREATE TABLE child (
             parent_id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED
         );
         CREATE TABLE transaction_rows (id INTEGER PRIMARY KEY);",
        )
        .expect("schema");
    (directory, path, connection)
}

fn prequeued_requests(transaction_first: bool) -> (JobReceiver<Job>, JobReply, JobReply) {
    let (transaction_reply, transaction_result) = mpsc::sync_channel(1);
    let transaction = Job::transaction(
        |connection| connection.execute("INSERT INTO transaction_rows VALUES (1)", &[]),
        ReplySlot::new(transaction_reply),
    );
    let (execute_reply, execute_result) = mpsc::sync_channel(1);
    let execute = Job::Execute(ExecuteWork {
        op: WriteOp::Raw {
            sql: "INSERT INTO child VALUES (999)".into(),
            params: vec![],
        },
        reply: ReplySlot::new(execute_reply),
    });
    let ordered = if transaction_first {
        [transaction, execute]
    } else {
        [execute, transaction]
    };
    let (sender, jobs) = tokio::sync::mpsc::channel(2);
    for job in ordered {
        sender.try_send(job).expect("prequeue request");
    }
    drop(sender);
    (jobs, transaction_result, execute_result)
}

fn run_writer(connection: Connection, jobs: JobReceiver<Job>) {
    let queued = Arc::new(TestQueue::default());
    *queued.lock() = 2;
    let (done, completed) = mpsc::sync_channel(1);
    let writer = thread::spawn(move || {
        writer_thread(
            connection,
            WriterParts {
                jobs,
                // The finite, already-disconnected queue ends collection. No
                // elapsed-time window determines which prequeued jobs are grouped.
                drain_budget: Duration::MAX,
                queued,
                done,
                finished: Arc::new(AtomicBool::new(false)),
            },
        );
    });
    completed
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("writer exits");
    crate::constants::join_test_thread(writer, "writer thread completion").expect("writer thread");
}
