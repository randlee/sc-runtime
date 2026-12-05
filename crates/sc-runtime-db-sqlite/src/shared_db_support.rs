use rusqlite::{Connection, Error as RusqliteError};
use sc_storage::StorageError;
use std::path::PathBuf;

pub(crate) type SqliteConnection = Connection;

#[derive(Debug, Clone)]
pub(crate) enum SharedDbTarget {
    Path(PathBuf),
    InMemory { uri: String },
}

impl SharedDbTarget {
    pub(crate) fn display(&self) -> String {
        match self {
            Self::Path(path) => path.display().to_string(),
            Self::InMemory { uri } => uri.clone(),
        }
    }
}

pub(crate) fn sqlite_open_error(target: &SharedDbTarget, source: RusqliteError) -> StorageError {
    sqlite_phase_error(
        target,
        "failed to open sqlite database",
        source,
        crate::constants::CODE_OPEN,
    )
}

pub(crate) fn sqlite_error(
    target: &SharedDbTarget,
    message: impl Into<String>,
    source: RusqliteError,
) -> StorageError {
    sqlite_phase_error(target, message, source, crate::constants::CODE_SQLITE)
}

pub(crate) fn sqlite_phase_error(
    target: &SharedDbTarget,
    message: impl Into<String>,
    source: RusqliteError,
    code: &'static str,
) -> StorageError {
    crate::error::failure(
        crate::error::sqlite_kind(&source),
        code,
        format!("{} ({}): {source}", message.into(), target.display()),
    )
    .with_source(source)
}
