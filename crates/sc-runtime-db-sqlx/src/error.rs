//! Shared mapping from SQLx failures to storage errors.
use sc_storage::{StorageError, StorageErrorKind};

pub(crate) fn map_error(error: sqlx::Error) -> StorageError {
    let schema = (StorageErrorKind::SchemaMismatch, "DBSX.DATABASE", false);
    let (kind, code, retryable) = match &error {
        sqlx::Error::PoolTimedOut => (StorageErrorKind::Timeout, "DBSX.POOL_TIMEOUT", true),
        sqlx::Error::PoolClosed => (StorageErrorKind::Closed, "DBSX.POOL_CLOSED", false),
        sqlx::Error::ColumnDecode { .. } => schema,
        sqlx::Error::Database(e) if schema_mismatch(e.code().as_deref()) => schema,
        sqlx::Error::Database(e)
            if serialization_failure(e.code().as_deref(), mysql_error_number(e.as_ref())) =>
        {
            (StorageErrorKind::Conflict, "DBSX.CONFLICT", true)
        }
        sqlx::Error::Database(e)
            if e.code().is_some_and(|s| s.starts_with("23"))
                || e.is_unique_violation()
                || e.is_foreign_key_violation()
                || e.is_check_violation()
                || matches!(e.kind(), sqlx::error::ErrorKind::NotNullViolation) =>
        {
            (StorageErrorKind::Constraint, "DBSX.CONSTRAINT", false)
        }
        sqlx::Error::Database(e)
            if unavailable(e.code().as_deref(), mysql_error_number(e.as_ref())) =>
        {
            // 1290 is broad; this adapter's row statements use it for read-only write refusal.
            (StorageErrorKind::Unavailable, "DBSX.DATABASE", false)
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

pub(crate) fn unsupported_type() -> StorageError {
    StorageError::new(
        StorageErrorKind::SchemaMismatch,
        "DBSX.DATABASE",
        "unsupported stored column type",
        false,
        "Inspect the column type.",
    )
}

fn schema_mismatch(s: Option<&str>) -> bool {
    matches!(s, Some("42703" | "42P01" | "42S22" | "42S02"))
}

fn serialization_failure(state: Option<&str>, number: Option<u16>) -> bool {
    matches!(state, Some("40001" | "40P01")) || number == Some(1213)
}

fn unavailable(state: Option<&str>, number: Option<u16>) -> bool {
    matches!(state, Some("53100" | "25006")) || matches!(number, Some(1114 | 1290 | 1836))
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
    use sc_storage::StorageErrorKind;

    #[derive(Debug)]
    struct DatabaseFailure(&'static str);
    impl std::fmt::Display for DatabaseFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("database failure")
        }
    }
    impl std::error::Error for DatabaseFailure {}
    impl sqlx::error::DatabaseError for DatabaseFailure {
        fn message(&self) -> &str {
            "database failure"
        }
        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(self.0.into())
        }
        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }
        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
        }
    }

    #[test]
    fn postgres_disk_full_and_read_only_are_unavailable() {
        for state in ["53100", "25006"] {
            let error = super::map_error(sqlx::Error::Database(Box::new(DatabaseFailure(state))));
            assert_eq!(
                error.kind(),
                StorageErrorKind::Unavailable,
                "SQLSTATE {state}"
            );
        }
    }

    #[test]
    fn sqlx_column_decode_is_a_schema_mismatch() {
        let source = "not an integer".parse::<i64>().unwrap_err();
        let error = super::map_error(sqlx::Error::ColumnDecode {
            index: "value".into(),
            source: Box::new(source),
        });
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    }

    #[test]
    fn mysql_full_and_read_only_errors_are_unavailable() {
        for number in [1114, 1290, 1836] {
            assert!(
                super::unavailable(None, Some(number)),
                "MySQL error {number}"
            );
        }
        assert!(super::unavailable(Some("25006"), None));
    }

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
