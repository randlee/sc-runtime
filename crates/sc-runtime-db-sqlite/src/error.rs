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
        crate::SqliteWriterError::Sqlite { source, .. }
        | crate::SqliteWriterError::Commit { source, .. } => sqlite_kind(source),
        crate::SqliteWriterError::ChannelClosed => Some(sc_storage::StorageErrorKind::Closed),
        crate::SqliteWriterError::QueueFull | crate::SqliteWriterError::DeadlineExceeded => {
            Some(sc_storage::StorageErrorKind::Timeout)
        }
        _ => None,
    }
}

pub(crate) fn storage_error(error: AtmError) -> sc_storage::StorageError {
    let retryable = error.code() == AtmErrorCode::DaemonConnectionSaturated;
    sc_storage::StorageError::new(
        error.kind(),
        error.code().as_str(),
        error.message(),
        retryable,
        crate::error_catalog::guidance(error.code()),
    )
    .with_source(error)
}

#[cfg(test)]
mod tests {
    use super::{AtmError, AtmErrorCode, sqlite_kind};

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
