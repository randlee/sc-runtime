use super::{SqlValue, SqliteWriterError};
use crate::{WRITE_DEADLINE, batch::Job};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::{fmt, path::Path, sync::Arc, time::Duration};
/// Handle for the single rusqlite writer thread.
///
/// Clones share the thread. Dropping the last handle asks the thread to exit
/// and joins it for up to five seconds.
///
/// `open`, `execute`, and `transaction` block the calling thread. From async
/// code, use the async storage API. Do not drop the last
/// handle on a runtime worker: the join blocks for up to five seconds.
/// Async callers use `Storage<T>` on the async database handle.
///
/// The writer thread is named `sqlite-writer:<file name>`, using the path's
/// file name. `:memory:` uses that string as the file name.
#[derive(Clone)]
#[must_use = "dropping the last handle joins the writer thread"]
pub struct SqliteWriter {
    shared: Arc<crate::writer::Writer>,
    #[cfg(test)]
    deadline: Option<Duration>,
}

impl SqliteWriter {
    /// Opens `path` and starts the writer thread.
    ///
    /// `:memory:` opens a private in-memory database. A filesystem path creates
    /// the file when it is missing. The parent directory must already exist.
    ///
    /// Before the first transaction, the writer sets `foreign_keys = ON`, a
    /// 5 second `busy_timeout`, and `journal_mode = WAL`. An in-memory database
    /// stays on SQLite's memory journal. These settings are fixed. `open` does
    /// not take options.
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_runtime_db_sqlite::blocking::{SqlValue, SqliteWriter};
    ///
    /// let writer = SqliteWriter::open(":memory:")?;
    /// writer.execute(
    ///     "CREATE TABLE note (body TEXT)",
    ///     &[],
    /// )?;
    /// let inserted = writer.execute(
    ///     "INSERT INTO note (body) VALUES (?1)",
    ///     &[SqlValue::Text("hello".to_owned())],
    /// )?;
    /// assert_eq!(inserted, 1);
    /// # Ok::<(), sc_runtime_db_sqlite::blocking::SqliteWriterError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`SqliteWriterError::Open`] when the file cannot be opened or the
    /// writer thread cannot start.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SqliteWriterError> {
        Self::open_inner(path.as_ref(), WRITE_DEADLINE)
    }

    /// Opens a writer whose calls wait `deadline` instead of [`WRITE_DEADLINE`].
    ///
    /// Production [`open`](Self::open) does not expose this knob.
    #[cfg(test)]
    pub(crate) fn open_with_deadline(
        path: impl AsRef<Path>,
        deadline: Duration,
    ) -> Result<Self, SqliteWriterError> {
        Self::open_inner(path.as_ref(), deadline)
    }

    fn open_inner(path: &Path, deadline: Duration) -> Result<Self, SqliteWriterError> {
        let options = crate::SqliteOpenOptions {
            write_deadline: deadline,
            ..Default::default()
        };
        crate::writer::Writer::open(path, options).map(Self::from_shared)
    }
    pub(crate) fn from_shared(shared: Arc<crate::writer::Writer>) -> Self {
        Self {
            shared,
            #[cfg(test)]
            deadline: None,
        }
    }

    fn deadline(&self) -> Duration {
        #[cfg(test)]
        if let Some(deadline) = self.deadline {
            return deadline;
        }
        self.shared.options.write_deadline
    }
    #[cfg(test)]
    pub(crate) fn with_test_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = Some(deadline);
        self
    }

    /// Enqueues one statement and waits until the batch that contains it commits.
    ///
    /// Contiguous `execute` calls share one savepoint inside one
    /// `BEGIN IMMEDIATE` transaction. The reply is the number of rows changed,
    /// and it is sent only after that outer commit.
    ///
    /// # Errors
    ///
    /// Returns [`SqliteWriterError::QueueFull`] when the queue cannot accept the
    /// job, [`SqliteWriterError::DeadlineExceeded`] when the job was accepted
    /// and no reply arrives in time, [`SqliteWriterError::ChannelClosed`] when
    /// the writer thread has exited, and [`SqliteWriterError::Sqlite`] or
    /// [`SqliteWriterError::Commit`] when the statement or the commit fails.
    pub fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<u64, SqliteWriterError> {
        let op = crate::writer::ops::WriteOp::Raw {
            sql: sql.to_owned(),
            params: params.to_vec(),
        };
        super::submit::call(&self.shared, self.deadline(), |reply| {
            Job::Execute(crate::batch::ExecuteWork { op, reply })
        })
    }

    /// Runs `body` alone on the writer thread.
    ///
    /// The body is not folded into another caller's `execute` batch. Its
    /// statements use [`super::WriterConn::execute`]. The reply is sent only
    /// after the outer commit. Dropping the body's savepoint rolls its writes
    /// back when `body` returns an error.
    ///
    /// The body must use only the [`super::WriterConn`] it is given. Do not
    /// capture a [`SqliteWriter`]: `execute` or `transaction` on a captured
    /// handle waits for this body to finish, and the body is waiting on that
    /// call, so the caller blocks until the ten second reply deadline. Do not drop
    /// the last [`SqliteWriter`] from the body. That drop joins the writer
    /// thread from the writer thread.
    ///
    /// `WriterConn::execute` does not return rows. `SELECT`,
    /// `INSERT ... RETURNING`, and `SELECT last_insert_rowid()` are
    /// unsupported. Put the new primary key in the bound parameters. Read
    /// committed rows from a separate connection after this method returns.
    ///
    /// # Errors
    ///
    /// Returns the same queue, deadline, and channel errors as [`Self::execute`].
    /// An error returned by `body` is returned to this caller after the rest of
    /// the outer batch commits or fails. A panic inside `body` closes the writer,
    /// and this call returns [`SqliteWriterError::ChannelClosed`].
    pub fn transaction<T, F>(&self, body: F) -> Result<T, SqliteWriterError>
    where
        F: for<'a> FnOnce(&mut super::WriterConn<'a>) -> Result<T, SqliteWriterError>
            + Send
            + 'static,
        T: Send + 'static,
    {
        super::submit::call(&self.shared, self.deadline(), |reply| {
            Job::transaction(body, reply)
        })
    }

    /// Enqueues a job that panics on the writer thread before commit.
    ///
    /// Every caller queued with that batch receives [`SqliteWriterError::ChannelClosed`].
    #[cfg(test)]
    pub(crate) fn panic_for_test(&self) -> Result<(), SqliteWriterError> {
        self.transaction::<(), _>(|_| panic!("sqlite writer panicked before commit"))
    }

    #[cfg(test)]
    pub(crate) fn wait_until_queued_for_test(&self, count: usize) {
        self.shared.queued.wait_until(count);
    }

    #[cfg(test)]
    pub(crate) fn finished_flag_for_test(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shared.finished)
    }
}

impl fmt::Debug for SqliteWriter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SqliteWriter")
            .field("deadline", &self.shared.options.write_deadline)
            .finish_non_exhaustive()
    }
}
