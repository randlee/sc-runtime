use std::error::Error;
use std::fmt;
use std::sync::Arc;

/// Error classification shared by database engines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StorageErrorKind {
    /// An engine constraint refused the write.
    Constraint,
    /// An operation reached its deadline.
    Timeout,
    /// The engine cannot accept work now, for example because it is full or read-only.
    Unavailable,
    /// The storage owner has shut down.
    Closed,
    /// A transaction must be repeated after a serialization failure.
    Conflict,
    /// The table does not match the row type, or a stored value cannot be read as the column's type.
    SchemaMismatch,
    /// A failure outside the other classifications.
    Other,
}

/// Typed storage failure, retaining the original engine source when present.
#[derive(Clone, Debug)]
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

    /// Retains an engine error shared by several callers without another wrapper.
    #[must_use]
    pub fn with_shared_source(mut self, source: Arc<dyn Error + Send + Sync>) -> Self {
        self.source = Some(source);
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
    /// Diagnostic message without the stable code or recovery guidance.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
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

    /// Constructs a non-retryable invalid-value error.
    pub fn invalid_value(message: &str) -> Self {
        Self::invalid("STO.INVALID_VALUE", message)
    }

    pub(crate) fn invalid(code: &'static str, message: &str) -> Self {
        Self::new(
            StorageErrorKind::Other,
            code,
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
