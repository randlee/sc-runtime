use std::fmt;

use serde::{Deserialize, Serialize};

pub use crate::error_codes::AtmErrorCode;

/// ATM's sole serializable error contract.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AtmError {
    code: AtmErrorCode,
    message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cause: Option<String>,
    #[serde(skip)]
    kind: Option<sc_storage::StorageErrorKind>,
}

impl AtmError {
    /// Constructs the canonical error shape through the centralized catalog.
    pub fn new(code: AtmErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            message: crate::error_catalog::render(code, detail),
            cause: None,
            kind: None,
        }
    }

    #[must_use]
    pub const fn code(&self) -> AtmErrorCode {
        self.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Returns the machine-preserved lower-level cause, when an adapter has one.
    #[must_use]
    pub fn cause(&self) -> Option<&str> {
        self.cause.as_deref()
    }

    /// Attaches a lower-level adapter cause without changing the stable code or message.
    #[must_use]
    pub fn with_cause(mut self, cause: impl fmt::Display) -> Self {
        self.cause = Some(cause.to_string());
        self
    }

    pub(crate) fn with_kind(mut self, kind: Option<sc_storage::StorageErrorKind>) -> Self {
        self.kind = kind;
        self
    }

    pub(crate) fn kind(&self) -> sc_storage::StorageErrorKind {
        self.kind.unwrap_or(match self.code {
            AtmErrorCode::DaemonConnectionSaturated
            | AtmErrorCode::MailboxLockFailed
            | AtmErrorCode::MailboxLockTimeout => sc_storage::StorageErrorKind::Timeout,
            _ => sc_storage::StorageErrorKind::Other,
        })
    }

    pub fn daemon_unavailable(message: impl Into<String>) -> Self {
        Self::new(AtmErrorCode::DaemonUnavailable, message)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(AtmErrorCode::MessageValidationFailed, message)
    }

    pub fn mailbox_read(message: impl Into<String>) -> Self {
        Self::new(AtmErrorCode::MailboxReadFailed, message)
    }

    pub fn mailbox_lock(message: impl Into<String>) -> Self {
        Self::new(AtmErrorCode::MailboxLockFailed, message)
    }

    pub fn mailbox_lock_timeout(path: &std::path::Path) -> Self {
        Self::new(
            AtmErrorCode::MailboxLockTimeout,
            format!("timed out waiting for mailbox lock on {}", path.display()),
        )
    }

    pub fn mailbox_write(message: impl Into<String>) -> Self {
        Self::new(AtmErrorCode::MailboxWriteFailed, message)
    }
}

impl fmt::Display for AtmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AtmError {}

pub(crate) fn sqlite_kind(error: &rusqlite::Error) -> Option<sc_storage::StorageErrorKind> {
    use sc_storage::StorageErrorKind as K;
    match error {
        rusqlite::Error::SqliteFailure(error, _) => match error.code {
            rusqlite::ffi::ErrorCode::DatabaseBusy | rusqlite::ffi::ErrorCode::DatabaseLocked => {
                Some(K::Timeout)
            }
            rusqlite::ffi::ErrorCode::DiskFull | rusqlite::ffi::ErrorCode::ReadOnly => {
                Some(K::Unavailable)
            }
            rusqlite::ffi::ErrorCode::ConstraintViolation => Some(K::Constraint),
            _ => None,
        },
        rusqlite::Error::Utf8Error(..)
        | rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::FromSqlConversionFailure(..)
        | rusqlite::Error::IntegralValueOutOfRange(..) => Some(K::SchemaMismatch),
        _ => None,
    }
}

pub(crate) fn writer_kind(
    error: &crate::SqliteWriterError,
) -> Option<sc_storage::StorageErrorKind> {
    match error {
        crate::SqliteWriterError::Sqlite {
            source,
            schema_mismatch,
            ..
        } => (*schema_mismatch)
            .then_some(sc_storage::StorageErrorKind::SchemaMismatch)
            .or_else(|| sqlite_kind(source)),
        crate::SqliteWriterError::Commit { source, .. } => sqlite_kind(source),
        crate::SqliteWriterError::ChannelClosed => Some(sc_storage::StorageErrorKind::Closed),
        crate::SqliteWriterError::QueueFull | crate::SqliteWriterError::DeadlineExceeded => {
            Some(sc_storage::StorageErrorKind::Timeout)
        }
        _ => None,
    }
}

pub(crate) fn storage_error(
    error: AtmError,
    known_phase: Option<&'static str>,
    append_cause: bool,
) -> sc_storage::StorageError {
    use crate::constants::*;
    let code = known_phase.unwrap_or(match (error.code(), error.kind()) {
        (AtmErrorCode::DaemonConnectionSaturated, _) => CODE_QUEUE_FULL,
        (AtmErrorCode::DaemonUnavailable, sc_storage::StorageErrorKind::Closed) => {
            CODE_CHANNEL_CLOSED
        }
        (AtmErrorCode::DaemonUnavailable, sc_storage::StorageErrorKind::Timeout)
        | (AtmErrorCode::MailboxLockTimeout, _) => CODE_DEADLINE_EXCEEDED,
        _ => CODE_SQLITE,
    });
    let (symptom, recovery) = match code {
        CODE_OPEN => (
            "SQLite database could not be opened",
            "Check the database path and access permissions, then open it again.",
        ),
        CODE_CHANNEL_CLOSED => (
            "SQLite operation channel is closed",
            "Reopen the database before submitting another operation.",
        ),
        CODE_QUEUE_FULL => (
            "SQLite operation capacity is exhausted",
            "Retry after capacity becomes available; this operation was not accepted.",
        ),
        CODE_DEADLINE_EXCEEDED => (
            "SQLite operation did not complete within its wait budget",
            "Check the database before retrying a write whose result is unknown.",
        ),
        CODE_COMMIT => (
            "SQLite transaction commit failed",
            "Inspect the source error and check the database before retrying.",
        ),
        _ => (
            "SQLite operation failed",
            "Inspect the source error and correct the SQLite operation before retrying.",
        ),
    };
    // Read-lane conversions have already replaced the native cause with their
    // own rendered wrapper. Keep that wrapper only in the diagnostic source.
    let detail = match error.cause().filter(|_| append_cause) {
        Some(cause) => format!("{symptom}: {cause}"),
        None => symptom.to_owned(),
    };
    let retryable = error.code() == AtmErrorCode::DaemonConnectionSaturated;
    sc_storage::StorageError::new(error.kind(), code, detail, retryable, recovery)
        .with_source(error)
}

#[cfg(test)]
mod tests {
    use super::{AtmError, AtmErrorCode, sqlite_kind, storage_error};

    #[test]
    fn public_copied_errors_use_neutral_sqlite_contract() {
        use AtmErrorCode::*;
        use sc_storage::StorageErrorKind as K;
        let cases = [
            (DaemonUnavailable, "DBSQ.SQLITE"),
            (DaemonConnectionSaturated, "DBSQ.QUEUE_FULL"),
            (MailboxReadFailed, "DBSQ.SQLITE"),
            (MailboxWriteFailed, "DBSQ.SQLITE"),
            (MailboxLockFailed, "DBSQ.SQLITE"),
            (MailboxLockTimeout, "DBSQ.DEADLINE_EXCEEDED"),
            (MessageValidationFailed, "DBSQ.SQLITE"),
        ];
        for (internal_code, expected_code) in cases {
            for carried in [
                None,
                Some(K::Constraint),
                Some(K::Timeout),
                Some(K::Unavailable),
                Some(K::Closed),
                Some(K::Conflict),
                Some(K::SchemaMismatch),
                Some(K::Other),
            ] {
                for phase in [None, Some("DBSQ.OPEN"), Some("DBSQ.COMMIT")] {
                    let internal = AtmError::new(internal_code, "ATM daemon mailbox message")
                        .with_kind(carried);
                    let kind = internal.kind();
                    let retryable = internal_code == DaemonConnectionSaturated;
                    let expected_code = phase.unwrap_or(match (internal_code, kind) {
                        (DaemonUnavailable, K::Closed) => "DBSQ.CHANNEL_CLOSED",
                        (DaemonUnavailable, K::Timeout) => "DBSQ.DEADLINE_EXCEEDED",
                        _ => expected_code,
                    });
                    let public = storage_error(internal, phase, true);
                    assert_eq!(public.code(), expected_code);
                    assert!(public.code().starts_with("DBSQ."));
                    assert_eq!(public.kind(), kind);
                    assert_eq!(public.retryable(), retryable);
                    for field in [
                        public.code().to_owned(),
                        public.to_string(),
                        public.recovery().to_owned(),
                    ] {
                        let field = field.to_ascii_lowercase();
                        for banned in ["atm", "daemon", "mailbox", "message"] {
                            assert!(!field.contains(banned), "{internal_code}: {field}");
                        }
                    }
                    let original = std::error::Error::source(&public)
                        .unwrap()
                        .downcast_ref::<AtmError>()
                        .unwrap();
                    assert_eq!(original.code(), internal_code);
                }
            }
        }
    }

    #[test]
    fn busy_and_locked_statement_errors_keep_their_existing_kinds() {
        for code in [rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_LOCKED] {
            let error = crate::SqliteWriterError::prepared(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                Some("controlled lock error".into()),
            ));
            assert_eq!(
                super::writer_kind(&error),
                Some(sc_storage::StorageErrorKind::Timeout)
            );
        }
    }

    #[test]
    fn read_wrapper_stays_in_the_source_without_becoming_public_detail() {
        let internal = AtmError::from(crate::ReadLaneError::Storage {
            code: AtmErrorCode::MailboxReadFailed,
            message: "ATM mailbox diagnostic".into(),
            cause: Some("original detail".into()),
            kind: sc_storage::StorageErrorKind::SchemaMismatch,
        });
        let original_cause = internal.cause().unwrap().to_owned();
        let public = storage_error(internal, None, false);
        assert_eq!(
            public.to_string(),
            "DBSQ.SQLITE: SQLite operation failed. Inspect the source error and correct the SQLite operation before retrying."
        );
        assert_eq!(public.kind(), sc_storage::StorageErrorKind::SchemaMismatch);
        let source = std::error::Error::source(&public)
            .unwrap()
            .downcast_ref::<AtmError>()
            .unwrap();
        assert_eq!(source.cause(), Some(original_cause.as_str()));
    }

    #[test]
    fn full_and_read_only_sqlite_errors_are_unavailable() {
        use rusqlite::ffi::Error;
        use sc_storage::StorageErrorKind;

        for code in [rusqlite::ffi::SQLITE_FULL, rusqlite::ffi::SQLITE_READONLY] {
            let error = rusqlite::Error::SqliteFailure(Error::new(code), None);
            assert_eq!(sqlite_kind(&error), Some(StorageErrorKind::Unavailable));
        }
    }

    #[test]
    fn serializes_only_the_error_contract() {
        let error = AtmError::new(AtmErrorCode::DaemonUnavailable, "daemon unavailable");

        assert_eq!(
            serde_json::to_string(&error).expect("serialize error"),
            r#"{"code":"ATM_DAEMON_UNAVAILABLE","message":"daemon unavailable\n  Recovery: Ensure atm-daemon binary is installed, then restore the single local daemon to a healthy serving state and retry."}"#
        );
    }

    #[test]
    fn adapter_cause_is_preserved_without_changing_the_error_code() {
        let error = AtmError::daemon_unavailable("daemon connection failed").with_cause(
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "connection refused"),
        );

        assert_eq!(error.code(), AtmErrorCode::DaemonUnavailable);
        assert_eq!(error.cause(), Some("connection refused"));
        assert!(
            serde_json::to_string(&error)
                .expect("serialize error")
                .contains(r#""cause":"connection refused""#)
        );
    }
}
