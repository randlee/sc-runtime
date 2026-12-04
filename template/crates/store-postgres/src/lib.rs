//! Application-owned Postgres schema setup.

use sc_storage::{StorageError, StorageErrorKind};
use sqlx::{Connection, postgres::PgConnection};

const CREATE_EXTENSION: &str = "CREATE EXTENSION IF NOT EXISTS pgcrypto";
const CREATE_WIDGETS: &str = "CREATE TABLE IF NOT EXISTS widgets (id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL)";

/// Creates the application's tables before its Postgres adapter is opened.
///
/// # Errors
/// Returns a typed storage error when the database or schema cannot be opened.
pub async fn setup(url: &str) -> Result<(), StorageError> {
    let mut connection = PgConnection::connect(url).await.map_err(setup_error)?;
    for statement in [CREATE_EXTENSION, CREATE_WIDGETS] {
        sqlx::query(statement)
            .execute(&mut connection)
            .await
            .map_err(setup_error)?;
    }
    Ok(())
}

fn setup_error(error: sqlx::Error) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STORE.SCHEMA_SETUP",
        format!(
            "failed to create application Postgres tables: {}",
            schema::redact_url_credentials(&error.to_string())
        ),
        false,
        "Check the database URL and permissions, then retry.",
    )
    .with_source(error)
}
