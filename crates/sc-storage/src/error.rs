use sc_lint_attributes::sc_lint as sc_record;
use std::error::Error;
use std::fmt;
use std::sync::Arc;

/// Error classification shared by database engines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[sc_record(record("REQ-STO-0004"))]
pub enum StorageErrorKind {
    /// An engine constraint refused the write.
    Constraint,
    /// An operation reached its deadline.
    Timeout,
    /// The storage owner has shut down.
    Closed,
    /// No worker or owner can take the request now; inspect `retryable` before retrying.
    Unavailable,
    /// A transaction must be repeated after a serialization failure; the
    /// failed attempt has been rolled back.
    Conflict,
    /// A schema registration was refused.
    SchemaMismatch,
    /// A failure outside the other classifications.
    Other,
}

/// Typed storage failure, retaining the original engine source when present.
#[derive(Clone, Debug)]
#[sc_record(record("REQ-STO-0004"))]
pub struct StorageError {
    kind: StorageErrorKind,
    code: &'static str,
    message: String,
    retryable: bool,
    recovery: String,
    source: Option<Arc<dyn Error + Send + Sync>>,
}

impl StorageError {
    /// Constructs an adapter error with its recorded stable code and recovery.
    pub fn new(
        kind: StorageErrorKind,
        code: &'static str,
        message: impl Into<String>,
        retryable: bool,
        recovery: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
            retryable,
            recovery: recovery.into(),
            source: None,
        }
    }

    /// Retains the original engine error without replacing its classification.
    #[must_use]
    pub fn with_source(mut self, source: impl Error + Send + Sync + 'static) -> Self {
        self.source = Some(Arc::new(source));
        self
    }

    /// Engine-neutral error kind.
    #[must_use]
    pub const fn kind(&self) -> StorageErrorKind {
        self.kind
    }
    /// Recorded stable machine code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }
    /// Whether repeating the call is safe.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.retryable
    }
    /// The caller's next step.
    #[must_use]
    pub fn recovery(&self) -> &str {
        &self.recovery
    }

    /// Retries a confirmed conflict up to five completed attempts, preserving its source.
    pub fn retry(&mut self, attempts: &mut usize) -> bool {
        *attempts += 1;
        if self.kind != StorageErrorKind::Conflict {
            return false;
        }
        self.retryable = true;
        *attempts < 5
    }
    /// Reports malformed row, value, key, filter or query input as `STO.INVALID`.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(
            StorageErrorKind::Other,
            "STO.INVALID",
            message,
            false,
            "Correct the row description or input before retrying.",
        )
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}. {}", self.code, self.message, self.recovery)
    }
}

impl Error for StorageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source
            .as_deref()
            .map(|source| source as &(dyn Error + 'static))
    }
}
