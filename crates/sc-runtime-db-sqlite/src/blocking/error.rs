use crate::constants::{
    CODE_CHANNEL_CLOSED, CODE_COMMIT, CODE_DEADLINE_EXCEEDED, CODE_OPEN, CODE_QUEUE_FULL,
    CODE_SQLITE, RECOVERY_CHANNEL_CLOSED, RECOVERY_COMMIT, RECOVERY_DEADLINE_EXCEEDED,
    RECOVERY_OPEN, RECOVERY_QUEUE_FULL, RECOVERY_SQLITE,
};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

/// Failure from opening the database or from a writer call.
///
/// [`Self::code`] is the stable code. [`Self::recovery`] is the next step.
/// Display text is `{code}: {symptom}; {recovery}`.
///
/// `QueueFull` means the job was not accepted and is safe to retry.
/// `DeadlineExceeded` means the job was accepted and the outcome is unknown:
/// the write may still commit, so a non-idempotent write must not be retried
/// until the caller checks the database. `ChannelClosed` means the writer
/// thread is gone; reopen with [`crate::blocking::SqliteWriter::open`].
///
/// `Error::source` on `Sqlite` and `Commit` is the underlying
/// [`rusqlite::Error`]. That type is part of this crate's public contract, so
/// the rusqlite 0.43 pin is the semver boundary. `Open` carries that same
/// rusqlite error, or the `std::io::Error` from starting the thread, when one
/// exists.
#[derive(Debug)]
#[non_exhaustive]
pub enum SqliteWriterError {
    /// The database file could not be opened or the writer thread did not start.
    ///
    /// Open did not accept a write. Fix the path and open again.
    Open {
        /// SQLite or thread-start message.
        message: String,
        /// Underlying rusqlite or I/O failure.
        ///
        /// May be absent when no underlying error is available.
        source: Option<Box<dyn Error + Send + Sync>>,
    },

    /// The writer thread has exited, or the reply channel closed before a reply.
    ///
    /// The handle cannot be reused. Reopen the database.
    ChannelClosed,

    /// The bounded queue could not accept the job.
    ///
    /// The statement did not run. Retrying the call is safe.
    QueueFull,

    /// The job was accepted and no reply arrived within the ten second reply deadline.
    ///
    /// The outcome is unknown. The writer may still commit the statement after
    /// this error is returned. Do not retry a non-idempotent write until the
    /// database has been checked.
    DeadlineExceeded,

    /// rusqlite reported a statement or transaction failure.
    ///
    /// `source` is the original [`rusqlite::Error`], not a reconstructed
    /// `SqliteFailure`.
    Sqlite {
        /// SQLite extended result code.
        sqlite_code: i32,
        /// SQLite message without the numeric code.
        message: String,
        /// Underlying rusqlite error.
        ///
        /// Shared across every caller in a failed batch. `rusqlite::Error` is
        /// not `Clone` on rusqlite 0.43, and this crate does not build a new
        /// `SqliteFailure`.
        source: Arc<rusqlite::Error>,
        schema_mismatch: bool,
    },

    /// The outer commit or a savepoint commit failed.
    ///
    /// The commit did not succeed. `source` is the original rusqlite error and
    /// `sqlite_code` is its extended result code.
    Commit {
        /// SQLite extended result code.
        sqlite_code: i32,
        /// Commit failure message.
        message: String,
        /// Underlying rusqlite error, shared with every caller of the commit.
        source: Arc<rusqlite::Error>,
    },
}

impl SqliteWriterError {
    /// Returns the stable code for this failure.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Open { .. } => CODE_OPEN,
            Self::ChannelClosed => CODE_CHANNEL_CLOSED,
            Self::QueueFull => CODE_QUEUE_FULL,
            Self::DeadlineExceeded => CODE_DEADLINE_EXCEEDED,
            Self::Sqlite { .. } => CODE_SQLITE,
            Self::Commit { .. } => CODE_COMMIT,
        }
    }

    /// Returns the recovery step for this failure.
    ///
    /// `QueueFull` is retryable. `DeadlineExceeded` is not a signal to retry
    /// a non-idempotent write. `ChannelClosed` means reopen.
    #[must_use]
    pub fn recovery(&self) -> &'static str {
        match self {
            Self::Open { .. } => RECOVERY_OPEN,
            Self::ChannelClosed => RECOVERY_CHANNEL_CLOSED,
            Self::QueueFull => RECOVERY_QUEUE_FULL,
            Self::DeadlineExceeded => RECOVERY_DEADLINE_EXCEEDED,
            Self::Sqlite { .. } => RECOVERY_SQLITE,
            Self::Commit { .. } => RECOVERY_COMMIT,
        }
    }

    pub(crate) fn sqlite(error: rusqlite::Error) -> Self {
        Self::typed_sqlite(error, false)
    }

    pub(crate) fn prepared(error: rusqlite::Error) -> Self {
        let schema_mismatch = is_generic_sqlite_error(&error);
        Self::typed_sqlite(error, schema_mismatch)
    }

    fn typed_sqlite(error: rusqlite::Error, schema_mismatch: bool) -> Self {
        let (sqlite_code, message, source) = sqlite_parts(error);
        Self::Sqlite {
            sqlite_code,
            message,
            source,
            schema_mismatch,
        }
    }

    pub(crate) fn generated(
        connection: &rusqlite::Connection,
        sql: &str,
        error: rusqlite::Error,
    ) -> Self {
        if is_generic_sqlite_error(&error)
            && let Err(prepare_error) = connection.prepare(sql)
        {
            return Self::prepared(prepare_error);
        }
        Self::sqlite(error)
    }

    pub(crate) fn commit(error: rusqlite::Error) -> Self {
        let (sqlite_code, message, source) = sqlite_parts(error);
        Self::Commit {
            sqlite_code,
            message,
            source,
        }
    }

    pub(crate) fn open(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Open {
            message: error.to_string(),
            source: Some(Box::new(error)),
        }
    }
}

impl fmt::Display for SqliteWriterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let symptom: std::borrow::Cow<'_, str> = match self {
            Self::Open { message, .. } => format!("open failed: {message}").into(),
            Self::ChannelClosed => "writer channel closed".into(),
            Self::QueueFull => "write queue full".into(),
            Self::DeadlineExceeded => "write deadline exceeded".into(),
            Self::Sqlite {
                sqlite_code,
                message,
                ..
            } => format!("sqlite error {sqlite_code}: {message}").into(),
            Self::Commit {
                sqlite_code,
                message,
                ..
            } => format!("commit failed: sqlite error {sqlite_code}: {message}").into(),
        };
        write!(formatter, "{}: {symptom}; {}", self.code(), self.recovery())
    }
}

impl Error for SqliteWriterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Open { source, .. } => source
                .as_ref()
                .map(|error| error.as_ref() as &(dyn Error + 'static)),
            Self::Sqlite { source, .. } | Self::Commit { source, .. } => Some(source.as_ref()),
            Self::ChannelClosed | Self::QueueFull | Self::DeadlineExceeded => None,
        }
    }
}

fn sqlite_parts(error: rusqlite::Error) -> (i32, String, Arc<rusqlite::Error>) {
    (sqlite_code(&error), sqlite_message(&error), Arc::new(error))
}

fn sqlite_code(error: &rusqlite::Error) -> i32 {
    error
        .sqlite_error()
        .map(|sqlite| sqlite.extended_code)
        .unwrap_or(0)
}

pub(crate) fn is_generic_sqlite_error(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqlInputError { error, .. } if error.code == rusqlite::ffi::ErrorCode::Unknown)
        || error.sqlite_error_code() == Some(rusqlite::ffi::ErrorCode::Unknown)
}

fn sqlite_message(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(_, Some(message)) => message.clone(),
        other => other.to_string(),
    }
}
