//! Shared mapping from SQLx failures to storage errors.
use sc_storage::{StorageError, StorageErrorKind};

pub(crate) fn map_error(error: sqlx::Error) -> StorageError {
    let (kind, code, retryable) = match &error {
        sqlx::Error::PoolTimedOut => (StorageErrorKind::Timeout, "DBSX.POOL_TIMEOUT", true),
        sqlx::Error::PoolClosed => (StorageErrorKind::Closed, "DBSX.POOL_CLOSED", false),
        sqlx::Error::Database(e) if schema_mismatch(e.code().as_deref()) => {
            (StorageErrorKind::SchemaMismatch, "DBSX.DATABASE", false)
        }
        sqlx::Error::Database(e)
            if serialization_failure(e.code().as_deref(), mysql_error_number(e.as_ref())) =>
        {
            (StorageErrorKind::Conflict, "DBSX.CONFLICT", true)
        }
        sqlx::Error::Database(e)
            if e.code().is_some_and(|s| s.starts_with("23"))
                || e.is_unique_violation()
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

fn schema_mismatch(s: Option<&str>) -> bool {
    matches!(s, Some("42703" | "42P01" | "42S22" | "42S02"))
}

fn serialization_failure(state: Option<&str>, number: Option<u16>) -> bool {
    matches!(state, Some("40001" | "40P01")) || number == Some(1213)
}

#[cfg(feature = "mysql")]
pub(crate) fn mysql_error_number(error: &dyn sqlx::error::DatabaseError) -> Option<u16> {
    error
        .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
        .map(|e| e.number())
}

#[cfg(not(feature = "mysql"))]
pub(crate) fn mysql_error_number(_: &dyn sqlx::error::DatabaseError) -> Option<u16> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn undefined_column_and_table_states_are_schema_mismatches() {
        assert!(super::schema_mismatch(Some("42703")));
        assert!(super::schema_mismatch(Some("42P01")));
        assert!(super::schema_mismatch(Some("42S22")));
        assert!(super::schema_mismatch(Some("42S02")));
        assert!(!super::schema_mismatch(Some("42000")));
    }

    #[test]
    fn mysql_deadlock_and_serialization_state_are_retryable_conflicts() {
        assert!(super::serialization_failure(Some("40001"), Some(1213)));
        assert!(super::serialization_failure(None, Some(1213)));
        assert!(super::serialization_failure(Some("40P01"), None));
        assert!(!super::serialization_failure(Some("23000"), Some(1062)));
    }
}
