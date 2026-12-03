//! Writer thread: one `BEGIN IMMEDIATE`, savepoint groups, reply after commit.
//!
//! Contiguous `execute` jobs share one savepoint. A `transaction` body runs on
//! its own savepoint and is not folded into that group. The caller is answered
//! only after the outer commit. A failed member rolls the group savepoint back
//! and the group is replayed one statement at a time.

use crate::constants::BUSY_TIMEOUT;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
#[cfg(test)]
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use rusqlite::params_from_iter;
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::BATCH_TIME_BUDGET;
use crate::SqlValue;
use crate::conn::WriterConn;
use crate::error::SqliteWriterError;

pub(crate) type Completion = Box<dyn FnOnce(Option<&SqliteWriterError>) + Send>;
type TransactionBody =
    Box<dyn FnOnce(Result<&mut Transaction<'_>, SqliteWriterError>) -> Completion + Send>;

pub(crate) struct ExecuteWork {
    pub(crate) sql: String,
    pub(crate) params: Vec<SqlValue>,
    pub(crate) reply: ReplySlot<u64>,
}

pub(crate) enum Job {
    Execute(ExecuteWork),
    Transaction(TransactionBody),
}
impl Job {
    pub(crate) fn transaction<T, F>(body: F, reply: ReplySlot<T>) -> Self
    where
        F: for<'a> FnOnce(&mut WriterConn<'a>) -> Result<T, SqliteWriterError> + Send + 'static,
        T: Send + 'static,
    {
        Self::Transaction(Box::new(move |transaction| {
            let result = transaction.and_then(|transaction| {
                in_savepoint(transaction, |connection| {
                    body(&mut WriterConn::new(connection))
                })
            });
            reply.completion(result)
        }))
    }
}

pub(crate) struct ReplySlot<T> {
    sender: Option<SyncSender<Result<T, SqliteWriterError>>>,
}

impl<T> ReplySlot<T> {
    pub(crate) fn new(sender: SyncSender<Result<T, SqliteWriterError>>) -> Self {
        Self {
            sender: Some(sender),
        }
    }

    fn completion(self, result: Result<T, SqliteWriterError>) -> Completion
    where
        T: Send + 'static,
    {
        Box::new(move |commit_error| {
            let result = match (result, commit_error) {
                (Ok(_), Some(error)) => Err(error.share()),
                (result, _) => result,
            };
            self.send(result);
        })
    }

    fn send(mut self, result: Result<T, SqliteWriterError>) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(result);
        }
    }
}

impl<T> Drop for ReplySlot<T> {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Err(SqliteWriterError::ChannelClosed));
        }
    }
}

pub(crate) struct WriterParts {
    pub(crate) jobs: Receiver<Job>,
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

    loop {
        let first = match jobs.recv() {
            Ok(job) => {
                #[cfg(test)]
                queued.received();
                job
            }
            Err(_) => break,
        };
        let mut batch = vec![first];
        collect_batch(
            &jobs,
            &mut batch,
            #[cfg(test)]
            &queued,
        );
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
    count: std::sync::Mutex<usize>,
    changed: std::sync::Condvar,
}

#[cfg(test)]
impl TestQueue {
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, usize> {
        self.count.lock().expect("test queue lock")
    }

    pub(crate) fn accept(&self, count: &mut usize) {
        *count += 1;
        self.changed.notify_all();
    }

    fn received(&self) {
        *self.lock() -= 1;
    }

    pub(crate) fn wait_until(&self, expected: usize) {
        let _guard = self
            .changed
            .wait_while(self.lock(), |count| *count < expected)
            .expect("test queue wait");
    }
}

fn collect_batch(jobs: &Receiver<Job>, batch: &mut Vec<Job>, #[cfg(test)] queued: &TestQueue) {
    let deadline = Instant::now() + BATCH_TIME_BUDGET;
    loop {
        match jobs.try_recv() {
            Ok(job) => {
                #[cfg(test)]
                queued.received();
                batch.push(job);
            }
            Err(TryRecvError::Empty) => {
                if Instant::now() >= deadline {
                    return;
                }
                thread::yield_now();
            }
            Err(TryRecvError::Disconnected) => return,
        }
    }
}

pub(crate) fn configure_connection(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    // WAL is the journal for a filesystem database. SQLite leaves an
    // in-memory database on the memory journal; that pragma still succeeds.
    connection.pragma_update(None, "journal_mode", "WAL")?;
    Ok(())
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
            Job::Execute(work) => {
                let mut group = vec![work];
                while matches!(jobs.peek(), Some(Job::Execute(_))) {
                    if let Some(Job::Execute(next)) = jobs.next() {
                        group.push(next);
                    }
                }
                replies.extend(run_execute_group(&mut transaction, group));
            }
            Job::Transaction(body) => replies.push(body(Ok(&mut transaction))),
        }
    }
    commit_and_reply(transaction, replies);
}

fn fail_batch(batch: impl Iterator<Item = Job>, error: rusqlite::Error) {
    let error = SqliteWriterError::sqlite(error);
    for job in batch {
        let reply = match job {
            Job::Execute(work) => work.reply.completion(Err(error.share())),
            Job::Transaction(body) => body(Err(error.share())),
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
        match execute_sql(&savepoint, &job.sql, &job.params) {
            Ok(count) => counts.push(count),
            Err(_) => {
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
    work.into_iter()
        .map(|job| {
            let result = in_savepoint(transaction, |connection| {
                execute_sql(connection, &job.sql, &job.params)
            });
            job.reply.completion(result)
        })
        .collect()
}

fn in_savepoint<T>(
    transaction: &mut Transaction<'_>,
    body: impl FnOnce(&Connection) -> Result<T, SqliteWriterError>,
) -> Result<T, SqliteWriterError> {
    let savepoint = transaction.savepoint().map_err(SqliteWriterError::sqlite)?;
    let value = body(&savepoint)?;
    savepoint.commit().map_err(SqliteWriterError::commit)?;
    Ok(value)
}

pub(crate) fn execute_sql(
    connection: &Connection,
    sql: &str,
    params: &[SqlValue],
) -> Result<u64, SqliteWriterError> {
    let changed = connection
        .execute(sql, params_from_iter(params))
        .map_err(SqliteWriterError::sqlite)?;
    Ok(u64::try_from(changed).unwrap_or(u64::MAX))
}

pub(crate) fn wait_reply<T>(
    receiver: &Receiver<Result<T, SqliteWriterError>>,
    deadline: Duration,
    started: Instant,
) -> Result<T, SqliteWriterError> {
    let remaining = deadline.saturating_sub(started.elapsed());
    match receiver.recv_timeout(remaining) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(SqliteWriterError::DeadlineExceeded),
        Err(RecvTimeoutError::Disconnected) => Err(SqliteWriterError::ChannelClosed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc};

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
        let (jobs, receiver) = mpsc::sync_channel(2);
        let (done, completion) = mpsc::sync_channel(1);
        let completion = Arc::new(Mutex::new(completion));
        let dropped = Arc::new(AtomicBool::new(false));
        let probe = ObserveDrop {
            completion: Arc::clone(&completion),
            dropped: Arc::clone(&dropped),
        };
        let (panic_reply, _panic_result) = mpsc::sync_channel(1);
        jobs.send(Job::transaction(
            |_| -> Result<(), SqliteWriterError> { panic!("writer panic") },
            ReplySlot::new(panic_reply),
        ))
        .expect("queue panic");
        let (reply, _result) = mpsc::sync_channel(1);
        jobs.send(Job::transaction(
            move |_| {
                drop(probe);
                Ok(())
            },
            ReplySlot::new(reply),
        ))
        .expect("queue body after panic");
        let queued = Arc::new(TestQueue::default());
        *queued.lock() = 2;
        thread::spawn(move || {
            writer_thread(
                Connection::open_in_memory().expect("connection"),
                WriterParts {
                    jobs: receiver,
                    queued,
                    done,
                    finished: Arc::new(AtomicBool::new(false)),
                },
            )
        })
        .join()
        .expect_err("writer panics without interception");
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
            Job::transaction(
                |_| -> Result<(), SqliteWriterError> { panic!("body panic") },
                ReplySlot::new(second),
            ),
            Job::transaction(
                move |_| {
                    drop(queued_capture);
                    Ok(())
                },
                ReplySlot::new(third),
            ),
        ];
        thread::spawn(move || process_batch(&mut connection, batch))
            .join()
            .expect_err("body panics");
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
