#![cfg(test)]
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::{CHANNEL_CAPACITY, SqlValue, SqliteWriter, SqliteWriterError};

fn assert_send_sync<T: Send + Sync>() {}

fn wait_until_queued(writer: &SqliteWriter, count: usize) {
    writer.wait_until_queued_for_test(count);
}

struct Hold {
    release: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<Result<(), SqliteWriterError>>>,
}

impl Hold {
    fn release(mut self) -> Result<(), SqliteWriterError> {
        self.signal();
        self.join()
    }

    fn signal(&mut self) {
        if let Some(release) = self.release.take() {
            let _ = release.send(());
        }
    }

    fn join(&mut self) -> Result<(), SqliteWriterError> {
        match self.thread.take() {
            Some(thread) => crate::constants::join_test_thread(thread, "thread thread completion")
                .expect("holder thread"),
            None => Ok(()),
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.signal();
        let _ = self.join();
    }
}

fn hold(writer: &SqliteWriter) -> Hold {
    let (release_tx, release_rx) = mpsc::channel();
    let (entered_tx, entered_rx) = mpsc::channel();
    let writer = writer
        .clone()
        .with_test_deadline(crate::constants::FAILURE_GUARD);
    let thread = thread::spawn(move || {
        writer.transaction(move |_connection| {
            entered_tx
                .send(())
                .map_err(|_| SqliteWriterError::ChannelClosed)?;
            crate::constants::await_test_release(&release_rx, "writer hold release");
            Ok(())
        })
    });
    entered_rx
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for writer to enter hold");
    Hold {
        release: Some(release_tx),
        thread: Some(thread),
    }
}

fn file_writer() -> (tempfile::TempDir, SqliteWriter) {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let writer = SqliteWriter::open(dir.path().join("db.sqlite"))
        .expect("open writer")
        .with_test_deadline(crate::constants::FAILURE_GUARD);
    (dir, writer)
}

fn names(path: &std::path::Path) -> Vec<String> {
    let connection = rusqlite::Connection::open(path).expect("read connection");
    connection
        .busy_timeout(Duration::from_secs(2))
        .expect("busy timeout");
    let mut statement = connection
        .prepare("SELECT name FROM item ORDER BY id")
        .expect("prepare");
    statement
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<Result<Vec<_>, _>>()
        .expect("rows")
}

#[test]
fn writer_is_send_and_sync() {
    assert_send_sync::<SqliteWriter>();
}

#[test]
fn error_display_and_source() {
    assert_eq!(
        SqliteWriterError::ChannelClosed.to_string(),
        "DBSQ.CHANNEL_CLOSED: writer channel closed; Reopen the database with SqliteWriter::open. The writer thread has exited."
    );
    assert_eq!(
        SqliteWriterError::QueueFull.to_string(),
        "DBSQ.QUEUE_FULL: write queue full; Retry the call. The job was not accepted."
    );
    assert_eq!(
        SqliteWriterError::DeadlineExceeded.to_string(),
        "DBSQ.DEADLINE_EXCEEDED: write deadline exceeded; Do not retry a non-idempotent write until you check the database. The job was accepted and may already be committed."
    );
    assert_eq!(SqliteWriterError::QueueFull.code(), "DBSQ.QUEUE_FULL");
    assert!(SqliteWriterError::QueueFull.recovery().contains("Retry"));
    assert!(
        SqliteWriterError::DeadlineExceeded
            .recovery()
            .contains("may already be committed")
    );
    assert!(
        SqliteWriterError::ChannelClosed
            .recovery()
            .contains("Reopen")
    );
    assert!(std::error::Error::source(&SqliteWriterError::QueueFull).is_none());
    let sqlite = SqliteWriterError::sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(1),
        Some("no such table: missing".to_owned()),
    ));
    assert_eq!(
        sqlite.to_string(),
        "DBSQ.SQLITE: sqlite error 1: no such table: missing; Read the SQLite code and the source error. This crate does not retry the statement."
    );
    assert!(std::error::Error::source(&sqlite).is_some());
    let commit = SqliteWriterError::commit(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(13),
        Some("disk full".to_owned()),
    ));
    assert_eq!(
        commit.to_string(),
        "DBSQ.COMMIT: commit failed: sqlite error 13: disk full; Read the SQLite code and the source error. The commit did not succeed."
    );
    assert!(
        std::error::Error::source(&commit)
            .and_then(|source| source.downcast_ref::<rusqlite::Error>())
            .is_some()
    );
    assert_eq!(commit.code(), "DBSQ.COMMIT");
}

#[test]
fn open_reports_a_missing_parent_directory() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let path = dir.path().join("missing-dir").join("db.sqlite");
    let error = SqliteWriter::open(&path).expect_err("missing parent");
    assert!(matches!(error, SqliteWriterError::Open { .. }));
    assert!(error.to_string().starts_with("DBSQ.OPEN: open failed:"));
    assert!(error.to_string().contains(error.recovery()));
    assert!(
        std::error::Error::source(&error)
            .and_then(|source| source.downcast_ref::<rusqlite::Error>())
            .is_some()
    );
}

#[test]
fn open_and_execute_round_trip() {
    let (dir, writer) = file_writer();
    writer
        .execute(
            "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .expect("create");
    let inserted = writer
        .execute(
            "INSERT INTO item (id, name) VALUES (?1, ?2)",
            &[SqlValue::Integer(1), SqlValue::Text("hello".to_owned())],
        )
        .expect("insert");
    assert_eq!(inserted, 1);
    assert_eq!(
        names(dir.path().join("db.sqlite").as_path()),
        vec!["hello".to_owned()]
    );
    let rendered = format!("{writer:?}");
    assert!(!rendered.contains("hello"));
    assert!(!rendered.contains("INSERT"));
}

#[test]
fn concurrent_executes_reply_after_commit() {
    let (dir, writer) = file_writer();
    let path = dir.path().join("db.sqlite");
    writer
        .execute(
            "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .expect("create");
    let held = hold(&writer);
    let first = writer.clone();
    let second = writer.clone();
    let first_path = path.clone();
    let second_path = path.clone();
    let first_call = thread::spawn(move || {
        let inserted = first.execute(
            "INSERT INTO item (id, name) VALUES (?1, ?2)",
            &[SqlValue::Integer(1), SqlValue::Text("a".to_owned())],
        )?;
        Ok::<_, SqliteWriterError>((inserted, names(&first_path).len()))
    });
    wait_until_queued(&writer, 1);
    let second_call = thread::spawn(move || {
        let inserted = second.execute(
            "INSERT INTO item (id, name) VALUES (?1, ?2)",
            &[SqlValue::Integer(2), SqlValue::Text("b".to_owned())],
        )?;
        Ok::<_, SqliteWriterError>((inserted, names(&second_path).len()))
    });
    wait_until_queued(&writer, 2);
    held.release().expect("release hold");
    let (first_inserted, first_visible) =
        crate::constants::join_test_thread(first_call, "first_call thread completion")
            .expect("first thread")
            .expect("first");
    let (second_inserted, second_visible) =
        crate::constants::join_test_thread(second_call, "second_call thread completion")
            .expect("second thread")
            .expect("second");
    assert_eq!(first_inserted, 1);
    assert_eq!(second_inserted, 1);
    assert_eq!(first_visible, 2);
    assert_eq!(second_visible, 2);
    assert_eq!(names(&path), vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn transaction_body_is_not_interleaved() {
    let (dir, writer) = file_writer();
    let path = dir.path().join("db.sqlite");
    writer
        .execute(
            "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .expect("create");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (proceed_tx, proceed_rx) = mpsc::channel();
    let body_writer = writer.clone();
    let body = thread::spawn(move || {
        body_writer.transaction(move |connection| {
            connection.execute(
                "INSERT INTO item (id, name) VALUES (?1, ?2)",
                &[SqlValue::Integer(1), SqlValue::Text("A".to_owned())],
            )?;
            entered_tx
                .send(())
                .map_err(|_| SqliteWriterError::ChannelClosed)?;
            crate::constants::await_test_release(&proceed_rx, "transaction body release");
            connection.execute(
                "INSERT INTO item (id, name) VALUES (?1, ?2)",
                &[SqlValue::Integer(2), SqlValue::Text("B".to_owned())],
            )?;
            let rendered = format!("{connection:?}");
            assert!(!rendered.contains("INSERT"));
            assert!(!rendered.contains("A"));
            Ok(())
        })
    });
    entered_rx
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for transaction body entry");
    let other = writer.clone();
    let other_call = thread::spawn(move || {
        other.execute(
            "INSERT INTO item (id, name) VALUES (?1, ?2)",
            &[SqlValue::Integer(3), SqlValue::Text("C".to_owned())],
        )
    });
    wait_until_queued(&writer, 1);
    proceed_tx.send(()).expect("proceed");
    crate::constants::join_test_thread(body, "body thread completion")
        .expect("body thread")
        .expect("transaction");
    crate::constants::join_test_thread(other_call, "other_call thread completion")
        .expect("other thread")
        .expect("execute");
    assert_eq!(
        names(&path),
        vec!["A".to_owned(), "B".to_owned(), "C".to_owned()]
    );
}

#[test]
fn savepoint_replay_keeps_the_statements_around_a_failure() {
    let (dir, writer) = file_writer();
    let path = dir.path().join("db.sqlite");
    writer
        .execute(
            "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .expect("create");
    let held = hold(&writer);
    let writers = [writer.clone(), writer.clone(), writer.clone()];
    let statements = [(1, "A", true), (1, "B", false), (3, "C", true)];
    let mut calls = Vec::new();
    for (index, ((id, name, _), caller)) in statements.iter().zip(writers).enumerate() {
        let id = *id;
        let name = (*name).to_owned();
        let call = thread::spawn(move || {
            caller.execute(
                "INSERT INTO item (id, name) VALUES (?1, ?2)",
                &[SqlValue::Integer(id), SqlValue::Text(name)],
            )
        });
        calls.push(call);
        wait_until_queued(&writer, index + 1);
    }
    held.release().expect("release hold");
    let mut results = Vec::new();
    for call in calls {
        results.push(
            crate::constants::join_test_thread(call, "call thread completion")
                .expect("replay thread"),
        );
    }
    assert!(results[0].is_ok());
    assert!(matches!(results[1], Err(SqliteWriterError::Sqlite { .. })));
    assert!(results[2].is_ok());
    assert_eq!(names(&path), vec!["A".to_owned(), "C".to_owned()]);
}

#[test]
fn dropping_the_last_handle_joins_within_shutdown_join() {
    let writer = SqliteWriter::open(":memory:")
        .expect("open")
        .with_test_deadline(crate::constants::FAILURE_GUARD);
    let finished = writer.finished_flag_for_test();
    let clone = writer.clone();
    drop(writer);
    assert!(!finished.load(Ordering::SeqCst));
    drop(clone);
    assert!(finished.load(Ordering::SeqCst));
}

#[test]
fn queue_full_returns_at_the_admission_deadline() {
    let writer = SqliteWriter::open(":memory:")
        .expect("open")
        .with_test_deadline(crate::constants::FAILURE_GUARD);
    writer
        .execute("CREATE TABLE filler (n INTEGER)", &[])
        .expect("create");
    let held = hold(&writer);
    let mut calls = Vec::with_capacity(CHANNEL_CAPACITY);
    for _ in 0..CHANNEL_CAPACITY {
        let writer = writer.clone();
        calls.push(thread::spawn(move || {
            writer.execute("INSERT INTO filler (n) VALUES (1)", &[])
        }));
    }
    wait_until_queued(&writer, CHANNEL_CAPACITY);
    let error = writer
        .clone()
        .with_test_deadline(Duration::ZERO)
        .execute("INSERT INTO filler (n) VALUES (1)", &[])
        .expect_err("one past capacity");
    assert!(matches!(error, SqliteWriterError::QueueFull));
    held.release().expect("release hold");
    for call in calls {
        crate::constants::join_test_thread(call, "call thread completion")
            .expect("filler thread")
            .expect("filler insert");
    }
}

#[test]
fn accepted_job_returns_deadline_exceeded_when_the_writer_is_held() {
    let deadline = Duration::ZERO;
    let dir = tempfile::TempDir::new().expect("temp dir");
    let writer =
        SqliteWriter::open_with_deadline(dir.path().join("db.sqlite"), deadline).expect("open");
    let held = hold(&writer);
    let caller = writer.clone();
    let call = thread::spawn(move || caller.execute("CREATE TABLE late (n INTEGER)", &[]));
    wait_until_queued(&writer, 1);
    let error = crate::constants::join_test_thread(call, "call thread completion")
        .expect("deadline thread")
        .expect_err("deadline");
    assert!(matches!(error, SqliteWriterError::DeadlineExceeded));
    // The held writer cannot answer the accepted job until it is released.
    let _ = held.release();
}

#[test]
fn transaction_panic_rolls_back_only_its_job_and_the_writer_survives() {
    let (directory, writer) = file_writer();
    writer
        .execute("CREATE TABLE item(id INTEGER PRIMARY KEY, name TEXT)", &[])
        .expect("table");
    let held = hold(&writer);
    let panic_writer = writer.clone();
    let first = writer.clone();
    let second = writer.clone();
    let panic_call = thread::spawn(move || {
        panic_writer.transaction::<(), _>(|connection| {
            connection.execute("INSERT INTO item VALUES (1, 'rolled back')", &[])?;
            panic!("transaction body panic");
        })
    });
    wait_until_queued(&writer, 1);
    let first_call = thread::spawn(move || first.execute("CREATE TABLE panic_a (n INTEGER)", &[]));
    wait_until_queued(&writer, 2);
    let second_call =
        thread::spawn(move || second.execute("CREATE TABLE panic_b (n INTEGER)", &[]));
    wait_until_queued(&writer, 3);
    held.release().expect("release hold");
    let error = crate::constants::join_test_thread(panic_call, "panic_call thread completion")
        .expect("panic thread")
        .expect_err("panicking job fails");
    assert!(matches!(error, SqliteWriterError::Sqlite { ref source, .. }
        if matches!(source.as_ref(), rusqlite::Error::UnwindingPanic)));
    crate::constants::join_test_thread(first_call, "first_call thread completion")
        .expect("first thread")
        .expect("first queued job commits");
    crate::constants::join_test_thread(second_call, "second_call thread completion")
        .expect("second thread")
        .expect("second queued job commits");
    writer
        .execute("INSERT INTO item VALUES (1, 'committed')", &[])
        .expect("reuse writer and rolled-back primary key");
    assert_eq!(names(&directory.path().join("db.sqlite")), ["committed"]);
}

#[test]
fn open_enforces_foreign_keys_and_wal() {
    let (dir, writer) = file_writer();
    let path = dir.path().join("db.sqlite");
    writer
        .execute("CREATE TABLE parent (id INTEGER PRIMARY KEY)", &[])
        .expect("parent");
    writer
        .execute(
            "CREATE TABLE child (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL REFERENCES parent(id))",
            &[],
        )
        .expect("child");
    let error = writer
        .execute(
            "INSERT INTO child (id, parent_id) VALUES (?1, ?2)",
            &[SqlValue::Integer(1), SqlValue::Integer(9)],
        )
        .expect_err("foreign key");
    assert!(matches!(error, SqliteWriterError::Sqlite { .. }), "{error}");
    let connection = rusqlite::Connection::open(&path).expect("read connection");
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("journal mode");
    assert_eq!(mode.to_ascii_lowercase(), "wal");
}

#[test]
fn writer_thread_is_named_for_the_database_file() {
    let (_dir, writer) = file_writer();
    let name = writer
        .transaction(|_connection| Ok(std::thread::current().name().unwrap_or_default().to_owned()))
        .expect("thread name");
    assert_eq!(name, "sqlite-writer:db.sqlite");
}

#[test]
fn single_failing_execute_returns_sqlite_error_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let writer = SqliteWriter::open_with_deadline(
        dir.path().join("db.sqlite"),
        crate::constants::FAILURE_GUARD,
    )
    .expect("open writer");
    writer
        .execute(
            "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            &[],
        )
        .expect("create");
    let result = writer.execute(
        "INSERT INTO item (id, name) VALUES (?1, ?2)",
        &[SqlValue::Integer(1), SqlValue::Null],
    );
    assert!(matches!(result, Err(SqliteWriterError::Sqlite { .. })));
    let path = dir.path().join("db.sqlite");
    assert!(names(&path).is_empty());
    writer
        .execute(
            "INSERT INTO item (id, name) VALUES (?1, ?2)",
            &[SqlValue::Integer(1), SqlValue::Text("valid".into())],
        )
        .expect("following insert");
    assert_eq!(names(&path), vec!["valid".to_owned()]);
}

#[test]
fn transaction_returns_an_owned_value_after_commit() {
    struct OwnedReply(Box<str>);
    let (dir, writer) = file_writer();
    writer
        .execute("CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT)", &[])
        .expect("create");
    let reply = writer
        .transaction(|connection| {
            connection.execute("INSERT INTO item (id, name) VALUES (1, 'committed')", &[])?;
            Ok(OwnedReply("typed reply".into()))
        })
        .expect("typed transaction");
    assert_eq!(&*reply.0, "typed reply");
    assert_eq!(names(&dir.path().join("db.sqlite")), ["committed"]);
}

#[test]
fn outer_commit_failure_reaches_successes_without_overwriting_body_errors() {
    let (dir, writer) = file_writer();
    writer
        .execute("CREATE TABLE parent (id INTEGER PRIMARY KEY)", &[])
        .expect("parent");
    writer.execute("CREATE TABLE child (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)", &[]).expect("child");
    let held = hold(&writer);
    let mut writes = Vec::new();
    for id in 1..=2 {
        let caller = writer.clone();
        writes.push(thread::spawn(move || {
            caller.execute(
                "INSERT INTO child (id, parent_id) VALUES (?1, 999)",
                &[SqlValue::Integer(id)],
            )
        }));
        wait_until_queued(&writer, id as usize);
    }
    let caller = writer.clone();
    let failed_body = thread::spawn(move || {
        caller.transaction(|connection| {
            connection.execute("INSERT INTO missing_table (n) VALUES (1)", &[])
        })
    });
    wait_until_queued(&writer, 3);
    held.release().expect("release hold");
    let errors: Vec<_> = writes
        .into_iter()
        .map(|call| {
            crate::constants::join_test_thread(call, "call thread completion")
                .expect("execute caller")
                .expect_err("deferred FK fails commit")
        })
        .collect();
    let [
        SqliteWriterError::Commit { source: first, .. },
        SqliteWriterError::Commit { source: second, .. },
    ] = errors.as_slice()
    else {
        panic!("successful statements must report commit failure: {errors:?}");
    };
    assert!(
        std::sync::Arc::ptr_eq(first, second),
        "same underlying commit error"
    );
    assert!(
        matches!(
            crate::constants::join_test_thread(failed_body, "failed_body thread completion")
                .expect("body caller"),
            Err(SqliteWriterError::Sqlite { .. })
        ),
        "the body error wins over outer commit failure"
    );
    let connection = rusqlite::Connection::open(dir.path().join("db.sqlite")).expect("reader");
    let count: i64 = connection
        .query_row("SELECT COUNT(*) FROM child", [], |row| row.get(0))
        .expect("rolled back rows");
    assert_eq!(count, 0);
}
