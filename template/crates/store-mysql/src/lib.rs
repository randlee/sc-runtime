//! Application-owned MySQL schema setup.

use sc_storage::{StorageError, StorageErrorKind};
use sqlx::{Connection, mysql::MySqlConnection};

const CREATE_WIDGETS: &str = "CREATE TABLE IF NOT EXISTS widgets (id VARCHAR(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL, name MEDIUMTEXT NOT NULL, PRIMARY KEY (id)) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci";

/// Creates the application's tables before its MySQL adapter is opened.
///
/// # Errors
/// Returns a typed storage error when the database or schema cannot be opened.
pub async fn setup(url: &str) -> Result<(), StorageError> {
    let mut connection = MySqlConnection::connect(url).await.map_err(setup_error)?;
    sqlx::query(CREATE_WIDGETS)
        .execute(&mut connection)
        .await
        .map_err(setup_error)?;
    Ok(())
}

fn setup_error(error: sqlx::Error) -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "STORE.SCHEMA_SETUP",
        format!(
            "failed to create application MySQL tables: {}",
            schema::redact_url_credentials(&error.to_string())
        ),
        false,
        "Check the database URL and permissions, then retry.",
    )
    .with_source(error)
}
