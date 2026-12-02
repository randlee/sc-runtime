//! Typed failures from [`crate::DaemonBuilder::run`].

use crate::constants::{
    CODE_BIND_FAILED, CODE_ENDPOINT_FAILED, CODE_INSTANCE_FAILED, CODE_LOCK_HELD,
    CODE_ROUTE_CONFLICT, CODE_SERVE_FAILED,
};
use std::fmt;

use sc_transport::TransportError;

/// Which assembly step produced a [`TransportError`].
pub(crate) enum TransportStep {
    /// Instance-root resolution.
    Instance,
    /// Endpoint resolution.
    Endpoint,
    /// Listener bind.
    Bind,
}

/// I/O failure retained for [`std::error::Error::source`].
///
/// [`std::io::Error`] is not [`Clone`] or [`PartialEq`]. This wrapper shares
/// one error and compares kind, OS code, and display text.
#[derive(Debug, Clone)]
pub struct IoCause(std::sync::Arc<std::io::Error>);

impl PartialEq for IoCause {
    fn eq(&self, other: &Self) -> bool {
        self.0.kind() == other.0.kind()
            && self.0.raw_os_error() == other.0.raw_os_error()
            && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for IoCause {}

impl std::error::Error for IoCause {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

impl std::fmt::Display for IoCause {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The assembly phase associated with a runtime failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RuntimeErrorKind {
    /// Another daemon owns the instance lock.
    LockHeld,
    /// Application stores could not be opened.
    StoresFailed,
    /// The instance root could not be prepared.
    InstanceFailed,
    /// The endpoint could not be resolved.
    EndpointFailed,
    /// The listener could not be bound.
    BindFailed,
    /// Serving the router failed.
    ServeFailed,
    /// A project route conflicts with a reserved route.
    RouteConflict,
}

/// Failure returned by [`crate::DaemonBuilder::run`].
///
/// `StoresFailed` carries plain text the application's stores closure built.
/// This crate does not name a store error type. `code` is `&'static str`.
/// `message`, `remediation`, and `cause` are owned strings. There is no
/// `AppName` variant. The type is not generic.
///
/// # Examples
///
/// ```
/// use sc_runtime::RuntimeError;
///
/// let err = RuntimeError::stores_failed(
///     "STORE.OPEN",
///     "the store did not open",
///     "check the database path",
///     None,
/// );
/// assert_eq!(err.code(), "STORE.OPEN");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    kind: RuntimeErrorKind,
    code: &'static str,
    message: String,
    remediation: String,
    cause: Option<String>,
    transport: Option<Box<TransportError>>,
    io: Option<IoCause>,
}

impl RuntimeError {
    /// Builds [`RuntimeErrorKind::StoresFailed`] from text the application owns.
    ///
    /// The stores closure maps its store error into this value. This crate
    /// does not downcast that error.
    #[must_use]
    pub fn stores_failed(
        code: &'static str,
        message: impl Into<String>,
        remediation: impl Into<String>,
        cause: Option<String>,
    ) -> Self {
        Self {
            kind: RuntimeErrorKind::StoresFailed,
            code,
            message: message.into(),
            remediation: remediation.into(),
            cause,
            transport: None,
            io: None,
        }
    }

    pub(crate) fn lock_held(cause: Option<String>) -> Self {
        Self {
            kind: RuntimeErrorKind::LockHeld,
            code: CODE_LOCK_HELD,
            message: "a daemon already holds the instance lock".to_owned(),
            remediation:
                "stop the other daemon for this instance root, or choose a different instance root"
                    .to_owned(),
            cause,
            transport: None,
            io: None,
        }
    }

    pub(crate) fn instance_failed(cause: impl Into<String>) -> Self {
        Self {
            kind: RuntimeErrorKind::InstanceFailed,
            code: CODE_INSTANCE_FAILED,
            message: "the instance root could not be prepared".to_owned(),
            remediation:
                "pass a directory the process can create as TransportConfig::instance_root"
                    .to_owned(),
            cause: Some(cause.into()),
            transport: None,
            io: None,
        }
    }

    /// Maps a transport failure onto the assembly step that produced it.
    pub(crate) fn from_transport(step: TransportStep, err: TransportError) -> Self {
        let remediation = err.recovery().to_owned();
        let cause = Some(format!("{}: {}", err.code(), err.fact_text()));
        let (kind, code, message) = match step {
            TransportStep::Instance => (
                RuntimeErrorKind::InstanceFailed,
                CODE_INSTANCE_FAILED,
                "the instance root could not be prepared",
            ),
            TransportStep::Endpoint => (
                RuntimeErrorKind::EndpointFailed,
                CODE_ENDPOINT_FAILED,
                "the endpoint could not be resolved",
            ),
            TransportStep::Bind => (
                RuntimeErrorKind::BindFailed,
                CODE_BIND_FAILED,
                "the listener could not be bound",
            ),
        };
        Self {
            kind,
            code,
            message: message.to_owned(),
            remediation,
            cause,
            transport: Some(Box::new(err)),
            io: None,
        }
    }

    pub(crate) fn serve_failed(cause: impl Into<String>) -> Self {
        Self {
            kind: RuntimeErrorKind::ServeFailed,
            code: CODE_SERVE_FAILED,
            message: "serving the router failed".to_owned(),
            remediation: "read the cause and start the daemon again".to_owned(),
            cause: Some(cause.into()),
            transport: None,
            io: None,
        }
    }

    pub(crate) fn serve_failed_io(err: std::io::Error) -> Self {
        let mut failure = Self::serve_failed(err.to_string());
        failure.io = Some(IoCause(std::sync::Arc::new(err)));
        failure
    }

    pub(crate) fn route_conflict(path: impl Into<String>) -> Self {
        let path = path.into();
        let mut reserved: Vec<_> = crate::router::reserved_paths(true)
            .map(|path| {
                if path == crate::constants::MCP {
                    path.to_owned()
                } else {
                    format!("GET {path}")
                }
            })
            .collect();
        let last = reserved.pop().unwrap_or_default();
        Self {
            kind: RuntimeErrorKind::RouteConflict,
            code: CODE_ROUTE_CONFLICT,
            message: format!("the project router already defines reserved path {path}"),
            remediation: format!(
                "remove {}, or {last} from the project router",
                reserved.join(", ")
            ),
            cause: Some(path),
            transport: None,
            io: None,
        }
    }

    /// Identifies the failed assembly or serving phase.
    #[must_use]
    pub fn kind(&self) -> RuntimeErrorKind {
        self.kind
    }

    /// Stable code for this failure.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// Message text.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Recovery text.
    #[must_use]
    pub fn remediation(&self) -> &str {
        &self.remediation
    }

    /// Optional cause text.
    #[must_use]
    pub fn cause(&self) -> Option<&str> {
        self.cause.as_deref()
    }

    /// Structured transport failure when this step came from `sc-transport`.
    ///
    /// [`Self::code`] still names the assembly step. The returned error keeps
    /// the transport code and fields. `None` when the cause is not a
    /// transport error.
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_runtime::RuntimeError;
    ///
    /// fn reads_transport_code(err: &RuntimeError) -> Option<&'static str> {
    ///     err.transport().map(sc_transport::TransportError::code)
    /// }
    ///
    /// let err = RuntimeError::stores_failed("STORE.OPEN", "closed", "check the path", None);
    /// assert!(reads_transport_code(&err).is_none());
    /// ```
    #[must_use]
    pub fn transport(&self) -> Option<&TransportError> {
        self.transport.as_deref()
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}. {}",
            self.code(),
            self.message(),
            self.remediation()
        )?;
        if let Some(cause) = self.cause() {
            write!(f, " ({cause})")?;
        }
        Ok(())
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        if let Some(io) = &self.io {
            return Some(io.0.as_ref());
        }
        self.transport()
            .map(|err| err as &(dyn std::error::Error + 'static))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_error_bounds<T: std::error::Error + Send + Sync + 'static>() {}

    #[test]
    fn stores_failed_fields_are_plain_text() {
        assert_error_bounds::<RuntimeError>();
        let err = RuntimeError::stores_failed(
            "STORE.OPEN",
            "the store did not open",
            "check the database path",
            Some("disk full".to_owned()),
        );
        assert_eq!(err.kind(), RuntimeErrorKind::StoresFailed);
        let RuntimeError {
            code,
            message,
            remediation,
            cause,
            ..
        } = err;
        let _code: &'static str = code;
        let _message: String = message;
        let _remediation: String = remediation;
        let _cause: Option<String> = cause;
        assert_eq!(_code, "STORE.OPEN");
        assert_eq!(_message, "the store did not open");
        assert_eq!(_remediation, "check the database path");
        assert_eq!(_cause.as_deref(), Some("disk full"));
    }

    #[test]
    fn serve_failed_io_preserves_source() {
        let err = RuntimeError::serve_failed_io(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "listener closed",
        ));
        let source = std::error::Error::source(&err).expect("io source");
        let io = source.downcast_ref::<std::io::Error>().expect("io::Error");
        assert_eq!(io.kind(), std::io::ErrorKind::ConnectionRefused);
        assert!(err.to_string().contains("listener closed"));
    }

    #[test]
    fn empty_transport_subjects_keep_the_separator_in_cause() {
        let cases = [
            (
                sc_transport::AppName::new("").unwrap_err(),
                "APP.INVALID_NAME: : name is empty; use 1..=64 bytes of ASCII letters, digits, '-' or '_'",
            ),
            (
                "".parse::<sc_transport::Endpoint>().unwrap_err(),
                "TRANSPORT.INVALID_ENDPOINT: : endpoint text is empty",
            ),
        ];
        for (error, expected) in cases {
            for step in [
                TransportStep::Instance,
                TransportStep::Endpoint,
                TransportStep::Bind,
            ] {
                let mapped = RuntimeError::from_transport(step, error.clone());
                assert_eq!(mapped.cause(), Some(expected));
            }
        }
    }

    #[test]
    fn transport_mapping_keeps_code_and_fields() {
        let missing = "not-an-endpoint"
            .parse::<sc_transport::Endpoint>()
            .expect_err("endpoint");
        for step in [
            TransportStep::Instance,
            TransportStep::Endpoint,
            TransportStep::Bind,
        ] {
            let err = RuntimeError::from_transport(step, missing.clone());
            let transport = err.transport().expect("structured transport error");
            assert_eq!(transport.code(), missing.code());
            assert_eq!(err.remediation(), missing.recovery());
            let cause = err.cause().expect("cause");
            assert!(cause.contains(missing.code()), "{cause}");
            assert!(cause.contains("not-an-endpoint"), "{cause}");
            assert!(
                cause.contains("endpoint must start with uds: or tcp:"),
                "{cause}"
            );
            assert_ne!(cause, missing.to_string());
            match transport {
                TransportError::InvalidEndpoint { source, detail, .. } => {
                    assert_eq!(source, "not-an-endpoint");
                    assert_eq!(detail, "endpoint must start with uds: or tcp:");
                }
                other => panic!("expected InvalidEndpoint, got {other:?}"),
            }
            let source = std::error::Error::source(&err).expect("source");
            let downcast = source
                .downcast_ref::<TransportError>()
                .expect("downcast to TransportError");
            assert_eq!(downcast, &missing);
        }
        let error = RuntimeError::from_transport(TransportStep::Endpoint, missing);
        assert_eq!(error.kind(), RuntimeErrorKind::EndpointFailed);
        assert!(error.transport().is_some());
    }
}
