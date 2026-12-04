// Application-owned SQLite schema setup.

use std::path::Path;

use sc_storage::{StorageError, StorageErrorKind};

const WIDGETS_SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS widgets (id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL);";

/// Creates the application's tables before its SQLite adapter is opened.
///
/// # Errors
/// Returns a typed storage error when the database or schema cannot be opened.
pub fn setup(path: impl AsRef<Path>) -> Result<(), StorageError> {
    let connection = rusqlite::Connection::open(path).map_err(setup_error)?;
    connection
        .execute_batch(WIDGETS_SCHEMA)
        .map_err(setup_error)?;
    Ok(())
}

fn setup_error(error: rusqlite::Error) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STORE.SCHEMA_SETUP",
        "failed to create application SQLite tables",
        false,
        "Check the database path and permissions, then retry.",
    )
    .with_source(error)
}
