use sc_storage::codes;

// REQ-DBSX-0002, REQ-DBSX-0006, REQ-DBSX-0007. Only the SQLSTATE
// identifies a serialization failure. Keep the driver as the original source.
pub(crate) fn driver(error: sqlx::Error, conflicts: &[&str]) -> sc_error::Error {
    let database = error.as_database_error();
    let state = database.and_then(|db| db.code());
    let failure = match &error {
        sqlx::Error::PoolClosed => codes::closed(&error),
        sqlx::Error::PoolTimedOut => codes::timeout(&error),
        _ if state.as_deref().is_some_and(|s| conflicts.contains(&s)) => {
            codes::write_conflict(&error)
        }
        _ if database.is_some_and(|db| {
            db.is_unique_violation() || db.is_foreign_key_violation() || db.is_check_violation()
        }) =>
        {
            codes::constraint(&error)
        }
        sqlx::Error::Io(_) => codes::store_unavailable(&error),
        _ if matches!(state.as_deref(), Some("57P03" | "08S01" | "08004")) => {
            codes::store_unavailable(&error)
        }
        _ => codes::other(&error),
    };
    failure
        .with_field("adapter_code", "STO.SQLX")
        .with_source(error)
}

#[cfg(test)]
mod tests {
    use sc_storage::{StorageError, codes};
    use std::error::Error as _;

    // REQ-DBSX-0007: caller retry is separate from transaction replay.
    #[test]
    fn pool_timeout_is_retryable() {
        let error = super::driver(sqlx::Error::PoolTimedOut, &[]);
        assert_eq!(error.code(), codes::TIMEOUT);
        assert_eq!(error.class(), codes::UNAVAILABLE);
        assert!(matches!(
            error.source().unwrap().downcast_ref::<sqlx::Error>(),
            Some(sqlx::Error::PoolTimedOut)
        ));
        assert!(!sc_storage::retry_conflict(&error, &mut 0));
        assert!(StorageError::of(&error).unwrap().retryable());
    }

    #[test]
    fn closed_pool_is_closed_and_not_retryable() {
        let error = super::driver(sqlx::Error::PoolClosed, &[]);
        assert_eq!(error.code(), codes::CLOSED);
        assert!(!StorageError::of(&error).unwrap().retryable());
    }

    #[derive(Debug)]
    struct CodedError(&'static str);

    impl std::fmt::Display for CodedError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(self.0)
        }
    }

    impl std::error::Error for CodedError {}

    impl sqlx::error::DatabaseError for CodedError {
        fn message(&self) -> &str {
            self.0
        }

        fn code(&self) -> Option<std::borrow::Cow<'_, str>> {
            Some(std::borrow::Cow::Borrowed(self.0))
        }

        fn kind(&self) -> sqlx::error::ErrorKind {
            sqlx::error::ErrorKind::Other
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
    }

    #[test]
    fn unavailable_driver_codes_are_not_pool_deadlines() {
        for code in ["57P03", "08S01", "08004"] {
            let error = super::driver(sqlx::Error::from(CodedError(code)), &[]);
            assert_eq!(error.code(), codes::STORE_UNAVAILABLE, "{code}");
            assert!(!StorageError::of(&error).unwrap().retryable(), "{code}");
        }
    }

    // REQ-RUN-0707: driver messages are never typed parameters.
    #[test]
    fn io_failure_keeps_source_without_copying_the_message_into_details() {
        let source = sqlx::Error::Io(std::io::Error::other("SENTINEL_SECRET"));
        let error = super::driver(source, &[]);
        assert_eq!(error.code(), codes::STORE_UNAVAILABLE);
        assert!(!StorageError::of(&error).unwrap().retryable());
        assert_eq!(
            error.fields().details,
            [("adapter_code", "STO.SQLX".into())]
        );
        assert!(error.source().unwrap().is::<sqlx::Error>());
    }

    // PostgreSQL deadlock_detected (40P01) is retried like a serialization failure.
    #[cfg(feature = "postgres")]
    #[test]
    fn postgres_deadlock_is_a_retryable_conflict() {
        for code in ["40001", "40P01"] {
            let error = super::driver(
                sqlx::Error::from(CodedError(code)),
                crate::postgres::CONFLICTS,
            );
            assert_eq!(error.code(), codes::WRITE_CONFLICT, "{code}");
            assert!(StorageError::of(&error).unwrap().retryable(), "{code}");
        }
    }
}
