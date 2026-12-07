use sc_storage::{StorageError as E, StorageErrorKind as K};
pub(crate) fn driver(e: sqlx::Error, conflicts: &[&str]) -> E {
    let code = e
        .as_database_error()
        .and_then(|e| e.code())
        .map(|c| c.into_owned());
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
        redact_url_credentials(&e.to_string()),
        conflict || unavailable,
        "Inspect the database failure.",
    )
}

fn redact_url_credentials(message: &str) -> String {
    let mut rest = message;
    let mut out = String::new();
    while let Some(scheme) = rest.find("://") {
        let split = scheme + 3;
        out.push_str(&rest[..split]);
        rest = &rest[split..];
        let end = rest
            .find(['/', ' ', '\n', '\r', '\t'])
            .unwrap_or(rest.len());
        let authority = &rest[..end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            if let Some(colon) = userinfo.find(':') {
                out.push_str(&userinfo[..colon]);
                out.push_str(":***@");
                out.push_str(&authority[at + 1..]);
            } else {
                out.push_str(authority);
            }
        } else {
            out.push_str(authority);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn pool_timeout_is_retryable() {
        let error = super::driver(sqlx::Error::PoolTimedOut, &[]);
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
            let error = super::driver(sqlx::Error::from(CodedError(code)), &[]);
            assert_eq!(
                error.kind(),
                sc_storage::StorageErrorKind::Unavailable,
                "{code}"
            );
            assert!(error.retryable(), "{code}");
        }
    }

    #[test]
    fn driver_message_redacts_url_credentials_and_drops_raw_source() {
        use std::error::Error;

        let error = super::driver(
            sqlx::Error::Protocol(
                "connection to mysql://operator:secret@db.example/widgets failed".into(),
            ),
            &[],
        );
        assert!(!error.to_string().contains("secret"), "{error}");
        assert!(error.to_string().contains("operator:***@"), "{error}");
        assert!(error.source().is_none());
    }
}
