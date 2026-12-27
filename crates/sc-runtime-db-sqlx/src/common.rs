use sc_storage::{compat::StorageError as E, compat::StorageErrorKind as K};
pub(crate) fn driver(e: sqlx::Error, conflicts: &[&str]) -> E {
    let code = e
        .as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned());
    let conflict = code.as_deref().is_some_and(|c| conflicts.contains(&c));
    let unavailable = matches!(e, sqlx::Error::PoolTimedOut | sqlx::Error::Io(_))
        || code
            .as_deref()
            .is_some_and(|code| matches!(code, "57P03" | "08S01" | "08004"));
    let kind = match e {
        sqlx::Error::PoolClosed => K::Closed,
        sqlx::Error::PoolTimedOut => K::Timeout,
        _ if conflict => K::Conflict,
        _ if e.as_database_error().is_some_and(|e| {
            e.is_unique_violation() || e.is_foreign_key_violation() || e.is_check_violation()
        }) =>
        {
            K::Constraint
        }
        _ if unavailable => K::Unavailable,
        _ => K::Other,
    };
    sc_storage::compat::new(
        kind,
        "STO.SQLX",
        e.to_string(),
        conflict || unavailable,
        "Inspect the database failure.",
    )
}

#[cfg(test)]
mod tests {
    use sc_storage::compat::AdapterError as _;
    #[test]
    fn pool_timeout_is_retryable() {
        let error = super::driver(sqlx::Error::PoolTimedOut, &[]);
        assert_eq!(error.kind(), sc_storage::compat::StorageErrorKind::Timeout);
        assert!(error.retryable());
    }

    #[test]
    fn closed_pool_is_closed_and_not_retryable() {
        let error = super::driver(sqlx::Error::PoolClosed, &[]);
        assert_eq!(error.kind(), sc_storage::compat::StorageErrorKind::Closed);
        assert!(!error.retryable());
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
    fn unavailable_driver_codes_are_retryable_for_both_engines() {
        for code in ["57P03", "08S01", "08004"] {
            let error = super::driver(sqlx::Error::from(CodedError(code)), &[]);
            assert_eq!(
                error.kind(),
                sc_storage::compat::StorageErrorKind::Unavailable,
                "{code}"
            );
            assert!(error.retryable(), "{code}");
        }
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
            assert_eq!(
                error.kind(),
                sc_storage::compat::StorageErrorKind::Conflict,
                "{code}"
            );
            assert!(error.retryable(), "{code}");
        }
    }
}
