//! Writer thread: one `BEGIN IMMEDIATE`, savepoint groups, reply after commit.
//!
//! Contiguous `execute` jobs share one savepoint. A `transaction` body runs on
//! its own savepoint and is not folded into that group. The caller is answered
//! only after the outer commit. A failed member rolls the group savepoint back
//! and the group is replayed one statement at a time.

#[cfg(all(test, feature = "blocking"))]
use crate::constants::BUSY_TIMEOUT;
pub(crate) use crate::reply::ReplySlot;
use crate::writer::ops::{ReadOp, ReadOutput, WriteOp};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
#[cfg(test)]
use std::sync::atomic::Ordering;
use std::sync::mpsc::SyncSender;
#[cfg(feature = "blocking")]
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{Receiver as JobReceiver, error::TryRecvError};

use rusqlite::params_from_iter;
use rusqlite::{Connection, Transaction, TransactionBehavior};

#[cfg(all(test, feature = "blocking"))]
use crate::BATCH_TIME_BUDGET;
use crate::SqliteWriterError;
#[cfg(any(test, feature = "blocking"))]
use crate::WriterConn;

pub(crate) type Completion = Box<dyn FnOnce(Option<&SqliteWriterError>) + Send>;
#[cfg(any(test, feature = "blocking"))]
type TransactionBody =
    Box<dyn FnOnce(Result<&mut Transaction<'_>, SqliteWriterError>) -> Completion + Send>;

pub(crate) struct ExecuteWork {
    pub(crate) op: WriteOp,
    pub(crate) reply: ReplySlot<u64>,
}

pub(crate) enum Job {
    #[cfg(feature = "async")]
    Schema(crate::schema::Work),
    Execute(ExecuteWork),
    #[cfg(any(test, feature = "blocking"))]
    Transaction(TransactionBody),
    Read(ReadOp, ReplySlot<ReadOutput>),
    #[cfg(feature = "async")]
    Begin(crate::transaction::Begin),
}
impl Job {
    #[cfg(any(test, feature = "blocking"))]
    pub(crate) fn transaction<T, F>(body: F, reply: ReplySlot<T>) -> Self
    where
        F: for<'a> FnOnce(&mut WriterConn<'a>) -> Result<T, SqliteWriterError> + Send + 'static,
        T: Send + 'static,
    {
        Self::Transaction(Box::new(move |transaction| {
            if reply.is_closed() {
                return reply.completion(Err(SqliteWriterError::ChannelClosed));
            }
            let result = transaction.and_then(|transaction| {
                in_savepoint(transaction, |connection| {
                    body(&mut WriterConn::new(connection))
                })
            });
            reply.completion(result)
        }))
    }
}

pub(crate) struct WriterParts {
    pub(crate) jobs: JobReceiver<Job>,
    pub(crate) drain_budget: Duration,
    #[cfg(test)]
    pub(crate) queued: std::sync::Arc<TestQueue>,
    pub(crate) done: SyncSender<()>,
    #[cfg(test)]
    pub(crate) finished: std::sync::Arc<AtomicBool>,
}

pub(crate) fn writer_thread(connection: Connection, parts: WriterParts) {
    let _finish = FinishOnExit {
        done: parts.done,
        #[cfg(test)]
        finished: parts.finished,
    };
    // Drop the connection and queued jobs before publishing completion.
    let mut connection = connection;
    let jobs = parts.jobs;
    #[cfg(test)]
    let queued = parts.queued;

    let mut jobs = jobs;
    let mut pending = None;
    loop {
        let first = match pending.take().or_else(|| jobs.blocking_recv()) {
            Some(job) => job,
            None => break,
        };
        #[cfg(test)]
        queued.received();
        if let Job::Read(op, reply) = first {
            if !reply.is_closed() {
                reply.send(op.execute(&connection));
            }
            continue;
        }
        let mut batch = vec![first];
        if matches!(batch.first(), Some(Job::Execute(_))) {
            pending = collect_batch(
                &mut jobs,
                &mut batch,
                parts.drain_budget,
                #[cfg(test)]
                &queued,
            );
        }
        process_batch(&mut connection, batch);
    }
}

struct FinishOnExit {
    done: SyncSender<()>,
    #[cfg(test)]
    finished: std::sync::Arc<AtomicBool>,
}

impl Drop for FinishOnExit {
    fn drop(&mut self) {
        #[cfg(test)]
        self.finished.store(true, Ordering::SeqCst);
        let _ = self.done.try_send(());
    }
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestQueue {
    count: std::sync::Mutex<isize>,
    changed: std::sync::Condvar,
}

#[cfg(test)]
impl TestQueue {
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, isize> {
        self.count.lock().expect("test queue lock")
    }

    pub(crate) fn accept(&self, count: &mut isize) {
        *count += 1;
        self.changed.notify_all();
    }

    fn received(&self) {
        *self.lock() -= 1;
    }

    #[cfg(feature = "blocking")]
    pub(crate) fn wait_until(&self, expected: usize) {
        let (guard, _) = self
            .changed
            .wait_timeout_while(self.lock(), crate::constants::HANDOFF_GUARD, |count| {
                *count < expected as isize
            })
            .expect("test queue wait");
        assert!(
            *guard >= expected as isize,
            "timed out waiting for {expected} queued jobs; observed {guard}"
        );
    }
}

fn collect_batch(
    jobs: &mut JobReceiver<Job>,
    batch: &mut Vec<Job>,
    budget: Duration,
    #[cfg(test)] queued: &TestQueue,
) -> Option<Job> {
    let started = Instant::now();
    loop {
        match jobs.try_recv() {
            Ok(job @ Job::Execute(_)) => {
                #[cfg(test)]
                queued.received();
                batch.push(job);
            }
            Ok(job) => return Some(job),
            Err(TryRecvError::Empty) => {
                if started.elapsed() >= budget {
                    return None;
                }
                thread::yield_now();
            }
            Err(TryRecvError::Disconnected) => return None,
        }
    }
}

#[cfg(all(test, feature = "blocking"))]
pub(crate) fn configure_connection(connection: &Connection) -> Result<(), rusqlite::Error> {
    configure_with_timeout(connection, BUSY_TIMEOUT, true)
}

pub(crate) fn configure_with_timeout(
    connection: &Connection,
    busy: Duration,
    writer: bool,
) -> Result<(), rusqlite::Error> {
    connection.busy_timeout(busy)?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    // WAL is the journal for a filesystem database. SQLite leaves an
    // in-memory database on the memory journal; that pragma still succeeds.
    // The pragma reports the mode now in force, so a refused WAL is checked.
    if writer {
        let mode: String =
            connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        require_wal(&mode)?;
        connection.pragma_update(None, "cache_size", -crate::constants::WRITER_CACHE_KIB)?;
    }
    Ok(())
}

/// Accepts `wal`, or `memory` for an in-memory database; any other mode means
/// SQLite declined WAL and readers would block the writer.
fn require_wal(mode: &str) -> Result<(), rusqlite::Error> {
    if mode.eq_ignore_ascii_case("wal") || mode.eq_ignore_ascii_case("memory") {
        Ok(())
    } else {
        Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
            Some(format!(
                "SQLite declined WAL journal mode: journal_mode is {mode}"
            )),
        ))
    }
}

fn process_batch(connection: &mut Connection, batch: Vec<Job>) {
    // Roll back before dropping queued bodies or completed user values on panic.
    let mut replies = Vec::new();
    let mut jobs = batch.into_iter().peekable();
    let mut transaction = match connection.transaction_with_behavior(TransactionBehavior::Immediate)
    {
        Ok(transaction) => transaction,
        Err(error) => {
            fail_batch(jobs, error);
            return;
        }
    };
    while let Some(job) = jobs.next() {
        match job {
            #[cfg(feature = "async")]
            Job::Schema(work) => replies.push(work.run(&mut transaction)),
            Job::Execute(work) => {
                let mut group = vec![work];
                while matches!(jobs.peek(), Some(Job::Execute(_))) {
                    if let Some(Job::Execute(next)) = jobs.next() {
                        group.push(next);
                    }
                }
                replies.extend(run_execute_group(&mut transaction, group));
            }
            #[cfg(any(test, feature = "blocking"))]
            Job::Transaction(body) => replies.push(body(Ok(&mut transaction))),
            Job::Read(op, reply) => reply.send(op.execute(&transaction)),
            #[cfg(feature = "async")]
            Job::Begin(begin) => {
                if let Some(reply) = crate::transaction::serve(&mut transaction, begin) {
                    replies.push(reply);
                }
            }
        }
    }
    commit_and_reply(transaction, replies);
}

fn fail_batch(batch: impl Iterator<Item = Job>, error: rusqlite::Error) {
    let error = SqliteWriterError::sqlite(error);
    for job in batch {
        let reply = match job {
            #[cfg(feature = "async")]
            Job::Schema(work) => work.fail(&error),
            Job::Execute(work) => work.reply.completion(Err(error.share())),
            #[cfg(any(test, feature = "blocking"))]
            Job::Transaction(body) => body(Err(error.share())),
            Job::Read(_, reply) => {
                reply.send(Err(error.share()));
                continue;
            }
            #[cfg(feature = "async")]
            Job::Begin(begin) => {
                begin.ready.send(Err(error.share()));
                continue;
            }
        };
        reply(None);
    }
}

fn commit_and_reply(transaction: Transaction<'_>, replies: Vec<Completion>) {
    let commit_error = transaction.commit().err().map(SqliteWriterError::commit);
    for reply in replies {
        reply(commit_error.as_ref());
    }
}

fn run_execute_group(transaction: &mut Transaction<'_>, work: Vec<ExecuteWork>) -> Vec<Completion> {
    let work: Vec<_> = work
        .into_iter()
        .filter(|job| !job.reply.is_closed())
        .collect();
    let savepoint = match transaction.savepoint() {
        Ok(savepoint) => savepoint,
        Err(error) => {
            let error = SqliteWriterError::sqlite(error);
            return work
                .into_iter()
                .map(|job| job.reply.completion(Err(error.share())))
                .collect();
        }
    };
    let mut counts = Vec::with_capacity(work.len());
    for job in &work {
        if job.reply.is_closed() {
            counts.push(0);
            continue;
        }
        match job.op.execute(&savepoint) {
            Ok(count) if job.op.stored(count) => counts.push(count),
            Ok(_) | Err(_) => {
                drop(savepoint);
                return replay(transaction, work);
            }
        }
    }
    let error = savepoint.commit().err().map(SqliteWriterError::commit);
    work.into_iter()
        .zip(counts)
        .map(|(job, count)| {
            let result = error.as_ref().map_or(Ok(count), |error| Err(error.share()));
            job.reply.completion(result)
        })
        .collect()
}

fn replay(transaction: &mut Transaction<'_>, work: Vec<ExecuteWork>) -> Vec<Completion> {
    let mut results: Vec<Result<u64, SqliteWriterError>> = (0..work.len()).map(|_| Ok(0)).collect();
    loop {
        if transaction.is_autocommit() {
            // SQLite discarded the outer transaction. The remaining independent
            // jobs must be replayed together inside a new durable transaction.
            if let Err(error) = transaction.execute_batch("BEGIN IMMEDIATE") {
                let error = SqliteWriterError::sqlite(error);
                for result in &mut results {
                    if result.is_ok() {
                        *result = Err(error.share());
                    }
                }
                break;
            }
        }
        for (job, result) in work.iter().zip(&mut results) {
            if result.is_err() {
                continue;
            }
            *result = if job.reply.is_closed() {
                Err(SqliteWriterError::ChannelClosed)
            } else {
                replay_one(transaction, &job.op)
            };
            if transaction.is_autocommit() {
                break;
            }
        }
        if !transaction.is_autocommit() {
            break;
        }
    }
    work.into_iter()
        .zip(results)
        .map(|(job, result)| job.reply.completion(result))
        .collect()
}

fn replay_one(transaction: &mut Transaction<'_>, op: &WriteOp) -> Result<u64, SqliteWriterError> {
    let savepoint = transaction.savepoint().map_err(SqliteWriterError::sqlite)?;
    let count = op.execute(&savepoint)?;
    // A refused typed write must roll back its trigger effects as well.
    if op.stored(count) {
        savepoint.commit().map_err(SqliteWriterError::commit)?;
    }
    Ok(count)
}

#[cfg(any(test, feature = "blocking"))]
fn in_savepoint<T>(
    transaction: &mut Transaction<'_>,
    body: impl FnOnce(&Connection) -> Result<T, SqliteWriterError>,
) -> Result<T, SqliteWriterError> {
    let savepoint = transaction.savepoint().map_err(SqliteWriterError::sqlite)?;
    let value = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(&savepoint)))
        .map_err(|_| SqliteWriterError::sqlite(rusqlite::Error::UnwindingPanic))??;
    savepoint.commit().map_err(SqliteWriterError::commit)?;
    Ok(value)
}

pub(crate) fn execute_sql(
    connection: &Connection,
    sql: &str,
    params: impl IntoIterator<Item = impl rusqlite::ToSql>,
) -> Result<u64, SqliteWriterError> {
    let changed = connection
        .prepare_cached(sql)
        .and_then(|mut statement| statement.execute(params_from_iter(params)))
        .map_err(SqliteWriterError::sqlite)?;
    Ok(u64::try_from(changed).unwrap_or(u64::MAX))
}

#[cfg(feature = "blocking")]
pub(crate) fn wait_reply<T>(
    receiver: &Receiver<Result<T, SqliteWriterError>>,
    deadline: Duration,
) -> Result<T, SqliteWriterError> {
    match receiver.recv_timeout(deadline) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(SqliteWriterError::DeadlineExceeded),
        Err(RecvTimeoutError::Disconnected) => Err(SqliteWriterError::ChannelClosed),
    }
}

#[cfg(all(test, feature = "blocking"))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc};

    #[test]
    fn refused_wal_is_an_error_and_wal_or_memory_is_accepted() {
        assert!(require_wal("wal").is_ok());
        assert!(require_wal("memory").is_ok());
        for refused in ["delete", "truncate", "persist", "off"] {
            let error = require_wal(refused).expect_err("refused mode");
            assert!(
                error.to_string().contains("declined WAL"),
                "{refused}: {error}"
            );
        }
    }

    #[test]
    fn writer_configuration_reports_wal_on_a_file_and_accepts_memory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = Connection::open(dir.path().join("wal.db")).expect("open file");
        configure_connection(&file).expect("configure file");
        let mode: String = file
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("mode");
        assert_eq!(mode, "wal");
        let memory = Connection::open_in_memory().expect("open memory");
        configure_connection(&memory).expect("configure memory");
        for writer in [&file, &memory] {
            let cache: i64 = writer
                .query_row("PRAGMA cache_size", [], |row| row.get(0))
                .expect("writer cache");
            assert_eq!(cache, -32768);
        }
        let reader = Connection::open(dir.path().join("wal.db")).expect("open reader");
        let original: i64 = reader
            .query_row("PRAGMA cache_size", [], |row| row.get(0))
            .expect("default reader cache");
        configure_with_timeout(&reader, BUSY_TIMEOUT, false).expect("configure reader");
        let cache: i64 = reader
            .query_row("PRAGMA cache_size", [], |row| row.get(0))
            .expect("reader cache");
        assert_eq!(cache, original);
    }

    struct ObserveDrop {
        completion: Arc<Mutex<Receiver<()>>>,
        dropped: Arc<AtomicBool>,
    }

    impl Drop for ObserveDrop {
        fn drop(&mut self) {
            assert!(matches!(
                self.completion
                    .lock()
                    .expect("completion receiver")
                    .try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
            self.dropped.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn queued_body_drops_before_completion_on_writer_panic() {
        let (jobs, receiver) = tokio::sync::mpsc::channel(2);
        let (done, completion) = mpsc::sync_channel(1);
        let completion = Arc::new(Mutex::new(completion));
        let dropped = Arc::new(AtomicBool::new(false));
        let probe = ObserveDrop {
            completion: Arc::clone(&completion),
            dropped: Arc::clone(&dropped),
        };
        let (panic_reply, _panic_result) = mpsc::sync_channel(1);
        // A fatal actor failure still disposes queued bodies before completion.
        jobs.blocking_send(Job::Transaction(Box::new(move |_| {
            let _reply = ReplySlot::<()>::new(panic_reply);
            panic!("writer infrastructure panic")
        })))
        .expect("queue panic");
        let (reply, _result) = mpsc::sync_channel(1);
        jobs.blocking_send(Job::transaction(
            move |_| {
                drop(probe);
                Ok(())
            },
            ReplySlot::new(reply),
        ))
        .expect("queue body after panic");
        let queued = Arc::new(TestQueue::default());
        *queued.lock() = 2;
        let writer = thread::spawn(move || {
            writer_thread(
                Connection::open_in_memory().expect("connection"),
                WriterParts {
                    jobs: receiver,
                    drain_budget: BATCH_TIME_BUDGET,
                    queued,
                    done,
                    finished: Arc::new(AtomicBool::new(false)),
                },
            )
        });
        crate::constants::join_test_thread(writer, "failed writer completion")
            .expect_err("writer infrastructure panics");
        assert!(dropped.load(Ordering::SeqCst));
        assert_eq!(
            completion.lock().expect("completion receiver").try_recv(),
            Ok(())
        );
    }

    #[test]
    fn panic_rolls_back_before_dropping_queued_bodies_and_completed_values() {
        struct WriteOnDrop {
            connection: Connection,
            succeeded: Arc<AtomicBool>,
        }
        impl Drop for WriteOnDrop {
            fn drop(&mut self) {
                self.succeeded.store(
                    self.connection
                        .execute("INSERT INTO observed DEFAULT VALUES", [])
                        .is_ok(),
                    Ordering::SeqCst,
                );
            }
        }
        let directory = tempfile::tempdir().expect("directory");
        let path = directory.path().join("drop.sqlite");
        let mut connection = Connection::open(&path).expect("writer");
        configure_connection(&connection).expect("configure");
        connection
            .execute("CREATE TABLE observed (id INTEGER PRIMARY KEY)", [])
            .expect("table");
        let completed = Arc::new(AtomicBool::new(false));
        let queued = Arc::new(AtomicBool::new(false));
        let observer = |succeeded| {
            let connection = Connection::open(&path).expect("observer");
            connection.busy_timeout(Duration::ZERO).expect("no wait");
            WriteOnDrop {
                connection,
                succeeded,
            }
        };
        let completed_value = observer(Arc::clone(&completed));
        let queued_capture = observer(Arc::clone(&queued));
        let (first, _first_result) = mpsc::sync_channel(1);
        let (second, _second_result) = mpsc::sync_channel(1);
        let (third, _third_result) = mpsc::sync_channel(1);
        let batch = vec![
            Job::transaction(move |_| Ok(completed_value), ReplySlot::new(first)),
            Job::Transaction(Box::new(move |_| {
                let _reply = ReplySlot::<()>::new(second);
                panic!("writer infrastructure panic")
            })),
            Job::transaction(
                move |_| {
                    drop(queued_capture);
                    Ok(())
                },
                ReplySlot::new(third),
            ),
        ];
        let writer = thread::spawn(move || process_batch(&mut connection, batch));
        crate::constants::join_test_thread(writer, "failed batch completion")
            .expect_err("writer infrastructure panics");
        assert!(
            completed.load(Ordering::SeqCst),
            "completed value drops after rollback"
        );
        assert!(
            queued.load(Ordering::SeqCst),
            "queued capture drops after rollback"
        );
        let reader = Connection::open(path).expect("reader");
        let count: i64 = reader
            .query_row("SELECT COUNT(*) FROM observed", [], |row| row.get(0))
            .expect("drop writes");
        assert_eq!(count, 2);
    }
}

#[cfg(all(test, feature = "blocking"))]
mod commit_tests {
    use super::*;
    #[test]
    fn committed_typed_write_survives_a_lost_reply() {
        let (_dir, path) = crate::test_rows::file();
        let row = crate::test_rows::Composite {
            tenant: "a".into(),
            n: 1,
            value: "durable".into(),
        };
        let op = WriteOp::write(&row).unwrap();
        let (reply, receiver) = std::sync::mpsc::sync_channel(1);
        let (committed, observed) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel();
        let writer_path = path.clone();
        let worker = std::thread::spawn(move || {
            let mut connection = Connection::open(writer_path).unwrap();
            configure_connection(&connection).unwrap();
            let mut transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let mut replies = run_execute_group(
                &mut transaction,
                vec![ExecuteWork {
                    op,
                    reply: ReplySlot::new(reply),
                }],
            );
            let reply = replies.pop().unwrap();
            let completion: Completion = Box::new(move |error| {
                assert!(error.is_none());
                committed.send(()).unwrap();
                crate::constants::await_test_release(&released, "held worker release");
                reply(error);
            });
            commit_and_reply(transaction, vec![completion]);
        });
        observed
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for observed");
        assert!(matches!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
        let reader = Connection::open(path).unwrap();
        assert_eq!(
            reader
                .query_row("SELECT value FROM composite", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "durable"
        );
        drop(receiver);
        release.send(()).unwrap();
        crate::constants::join_test_thread(worker, "worker thread completion").unwrap();
        assert_eq!(
            reader
                .query_row("SELECT COUNT(*) FROM composite", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}

#[cfg(all(test, feature = "blocking"))]
mod isolation_tests;

#[cfg(all(test, feature = "blocking"))]
mod rollback_tests;
