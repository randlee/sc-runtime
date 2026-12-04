//! Shared mapping from SQLx failures to storage errors.
use sc_storage::{StorageError, StorageErrorKind};

pub(crate) fn map_error(error: sqlx::Error) -> StorageError {
    let (kind, code, retryable) = match &error {
        sqlx::Error::PoolTimedOut => (StorageErrorKind::Timeout, "DBSX.POOL_TIMEOUT", true),
        sqlx::Error::PoolClosed => (StorageErrorKind::Closed, "DBSX.POOL_CLOSED", false),
        sqlx::Error::Database(e) if e.code().as_deref() == Some("40001") => {
            (StorageErrorKind::Conflict, "DBSX.CONFLICT", true)
        }
        sqlx::Error::Database(e)
            if e.is_unique_violation()
                || e.is_foreign_key_violation()
                || e.is_check_violation() =>
        {
            (StorageErrorKind::Constraint, "DBSX.CONSTRAINT", false)
        }
        _ => (StorageErrorKind::Other, "DBSX.DATABASE", false),
    };
    StorageError::new(
        kind,
        code,
        error.to_string(),
        retryable,
        "Inspect the database error before retrying.",
    )
    .with_source(error)
}
