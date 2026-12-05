use crate::constants::{CODE_SQLITE, RECOVERY_SQLITE};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

/// Native statement failure retained by the generic operation implementation.
#[derive(Debug)]
pub(crate) enum SqliteWriterError {
    Sqlite {
        sqlite_code: i32,
        message: String,
        source: Arc<rusqlite::Error>,
    },
}

impl SqliteWriterError {
    pub(crate) fn sqlite(error: rusqlite::Error) -> Self {
        let (sqlite_code, message, source) = sqlite_parts(error);
        Self::Sqlite {
            sqlite_code,
            message,
            source,
        }
    }
}
impl fmt::Display for SqliteWriterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Sqlite {
            sqlite_code,
            message,
            ..
        } = self;
        write!(
            formatter,
            "{CODE_SQLITE}: sqlite error {sqlite_code}: {message}; {RECOVERY_SQLITE}"
        )
    }
}
impl Error for SqliteWriterError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        let Self::Sqlite { source, .. } = self;
        Some(source.as_ref())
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

fn sqlite_message(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(_, Some(message)) => message.clone(),
        other => other.to_string(),
    }
}
