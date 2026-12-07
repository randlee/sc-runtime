use sc_storage::{StorageError as E, StorageErrorKind as K};
// `code` names a database error the way the engine documents it.
pub(crate) fn driver(
    e: sqlx::Error,
    conflicts: &[&str],
    code: fn(&dyn sqlx::error::DatabaseError) -> Option<String>,
) -> E {
    let code = e.as_database_error().and_then(code);
    let conflict = code.as_deref().is_some_and(|c| conflicts.contains(&c));
    let unavailable = matches!(
        e,
        sqlx::Error::PoolClosed | sqlx::Error::PoolTimedOut | sqlx::Error::Io(_)
    ) || code.as_deref().is_some_and(|code| {
        matches!(
            code,
            "57P03" | "08S01" | "08004" | "1040" | "1205" | "1213" | "2006" | "2013"
        )
    });
    let kind = if conflict {
        K::Conflict
    } else if e.as_database_error().is_some_and(|e| {
        e.is_unique_violation() || e.is_foreign_key_violation() || e.is_check_violation()
    }) {
        K::Constraint
    } else if unavailable {
        K::Unavailable
    } else {
        K::Other
    };
    E::new(
        kind,
        "STO.SQLX",
        e.to_string(),
        conflict || unavailable,
        "Inspect the database failure.",
    )
}

#[cfg(test)]
mod tests {
    fn postgres_code(e: &dyn sqlx::error::DatabaseError) -> Option<String> {
        e.code().map(|c| c.into_owned())
    }
    #[test]
    fn pool_timeout_is_retryable() {
        let error = super::driver(sqlx::Error::PoolTimedOut, &[], postgres_code);
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Unavailable);
        assert!(error.retryable());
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
        for code in [
            "57P03", "08S01", "08004", "1040", "1205", "1213", "2006", "2013",
        ] {
            let error = super::driver(sqlx::Error::from(CodedError(code)), &[], postgres_code);
            assert_eq!(
                error.kind(),
                sc_storage::StorageErrorKind::Unavailable,
                "{code}"
            );
            assert!(error.retryable(), "{code}");
        }
    }
}
