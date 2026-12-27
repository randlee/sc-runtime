//! Typed failures from [`crate::DaemonBuilder::run`].

use crate::constants::{
    CODE_BIND_FAILED, CODE_ENDPOINT_FAILED, CODE_INSTANCE_FAILED, CODE_LOCK_HELD,
    CODE_ROUTE_CONFLICT, CODE_SERVE_FAILED,
};
use std::fmt;

#[cfg(test)]
use sc_transport::TransportError;

const INSTANCE_FAILED_MESSAGE: &str = "the instance root could not be prepared";

pub(crate) fn transport_cause(error: &sc_error::Error) -> String {
    let fields = error.fields();
    let text = |key| {
        fields.details.iter().find_map(|(name, value)| {
            if *name == key
                && let sc_error::Field::Text(text) = value
            {
                return Some(text.as_str());
            }
            None
        })
    };
    let subject = text("name")
        .or_else(|| text("source"))
        .or_else(|| text("endpoint"))
        .map(str::to_owned)
        .or_else(|| {
            fields.details.iter().find_map(|(name, value)| {
                if *name == "status" {
                    Some(format!("http {}", value.to_json()))
                } else {
                    None
                }
            })
        });
    let mut detail = text("detail").map(str::to_owned).unwrap_or_else(|| {
        std::error::Error::source(error)
            .map(ToString::to_string)
            .unwrap_or_else(|| error.message().into_owned())
    });
    if let Some(preview) = text("body_preview").filter(|preview| !preview.is_empty()) {
        detail.push_str(": ");
        detail.push_str(preview);
    }
    match subject {
        Some(subject) => format!("{}: {subject}: {detail}", error.code()),
        None => format!("{}: {detail}", error.code()),
    }
}

// D69: temporary until RuntimeError's own shared-error conversion in .18.
#[derive(Debug, Clone)]
struct TransportFailure(sc_error::Error);

impl PartialEq for TransportFailure {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_json() == other.0.to_json()
    }
}

impl Eq for TransportFailure {}

/// Which assembly step produced a transport error.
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
pub(crate) struct IoCause(std::sync::Arc<std::io::Error>);

impl PartialEq for IoCause {
    fn eq(&self, other: &Self) -> bool {
        self.0.kind() == other.0.kind()
            && self.0.raw_os_error() == other.0.raw_os_error()
            && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for IoCause {}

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
    /// The configured UI directory is relative.
    UiDirRelative,
    /// A configured Host entry is not an HTTP authority.
    HostEntryInvalid,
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
    transport: Option<Box<TransportFailure>>,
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
        Self::new(
            RuntimeErrorKind::StoresFailed,
            code,
            message,
            remediation,
            cause,
        )
    }

    fn new(
        kind: RuntimeErrorKind,
        code: &'static str,
        message: impl Into<String>,
        remediation: impl Into<String>,
        cause: Option<String>,
    ) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
            remediation: remediation.into(),
            cause,
            transport: None,
            io: None,
        }
    }

    pub(crate) fn ui_dir_relative(dir: &std::path::Path) -> Self {
        Self::new(
            RuntimeErrorKind::UiDirRelative,
            crate::constants::CODE_UI_DIR_RELATIVE,
            "the UI directory is relative",
            "resolve ui_dir to an absolute path",
            Some(dir.display().to_string()),
        )
    }

    pub(crate) fn host_entry_invalid(host: &str) -> Self {
        Self::new(
            RuntimeErrorKind::HostEntryInvalid,
            crate::constants::CODE_HOST_ENTRY_INVALID,
            "a Host allow-list entry is invalid",
            "use host or host:port with bracketed IPv6 literals",
            Some(host.into()),
        )
    }

    pub(crate) fn lock_held() -> Self {
        Self::new(
            RuntimeErrorKind::LockHeld,
            CODE_LOCK_HELD,
            "a daemon already holds the instance lock",
            "stop the other daemon for this instance root, or choose a different instance root",
            None,
        )
    }

    pub(crate) fn instance_failed(cause: std::io::Error) -> Self {
        let mut failure = Self::new(
            RuntimeErrorKind::InstanceFailed,
            CODE_INSTANCE_FAILED,
            INSTANCE_FAILED_MESSAGE,
            "pass a directory the process can create as TransportConfig::instance_root",
            Some(cause.to_string()),
        );
        failure.io = Some(IoCause(std::sync::Arc::new(cause)));
        failure
    }

    pub(crate) fn instance_failed_at(
        operation: &str,
        path: &std::path::Path,
        cause: std::io::Error,
    ) -> Self {
        let detail = format!("{operation} {}: {cause}", path.display());
        let mut failure = Self::instance_failed(cause);
        failure.cause = Some(detail);
        failure
    }

    /// Maps a transport failure onto the assembly step that produced it.
    pub(crate) fn from_transport(step: TransportStep, err: sc_error::Error) -> Self {
        let remediation = err.fields().hints.join(" ");
        let cause = Some(transport_cause(&err));
        let (kind, code, message) = match step {
            TransportStep::Instance => (
                RuntimeErrorKind::InstanceFailed,
                CODE_INSTANCE_FAILED,
                INSTANCE_FAILED_MESSAGE,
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
        let mut failure = Self::new(kind, code, message, remediation, cause);
        failure.transport = Some(Box::new(TransportFailure(err)));
        failure
    }

    pub(crate) fn serve_failed(cause: impl Into<String>) -> Self {
        Self::new(
            RuntimeErrorKind::ServeFailed,
            CODE_SERVE_FAILED,
            "serving the router failed",
            "read the cause and start the daemon again",
            Some(cause.into()),
        )
    }

    pub(crate) fn serve_failed_io(err: std::io::Error) -> Self {
        let mut failure = Self::serve_failed(err.to_string());
        failure.io = Some(IoCause(std::sync::Arc::new(err)));
        failure
    }

    pub(crate) fn route_conflict(path: impl Into<String>) -> Self {
        let path = path.into();
        Self::new(
            RuntimeErrorKind::RouteConflict,
            CODE_ROUTE_CONFLICT,
            format!("the project router already defines reserved path {path}"),
            format!("remove {path} from the project router"),
            Some(path),
        )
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
    ///     err.transport().map(|error| error.code().wire())
    /// }
    ///
    /// let err = RuntimeError::stores_failed("STORE.OPEN", "closed", "check the path", None);
    /// assert!(reads_transport_code(&err).is_none());
    /// ```
    #[must_use]
    pub fn transport(&self) -> Option<&sc_error::Error> {
        self.transport.as_deref().map(|failure| &failure.0)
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

    // D69: the temporary storage bridge retains Eq over the complete wire error.
    #[test]
    fn transport_equality_keeps_fields_and_sources() {
        let error = sc_transport::codes::bind("tcp:127.0.0.1:9")
            .with_source(std::io::Error::other("bind refused"));
        let mapped = || RuntimeError::from_transport(TransportStep::Bind, error.clone());
        assert_eq!(mapped(), mapped());
        for changed in [
            error.clone().with_field("extra", "different"),
            error
                .clone()
                .with_source(std::io::Error::other("different source")),
        ] {
            assert_ne!(
                mapped(),
                RuntimeError::from_transport(TransportStep::Bind, changed)
            );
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
            assert_eq!(err.remediation(), missing.fields().hints.join(" "));
            let cause = err.cause().expect("cause");
            assert!(cause.contains(missing.code().wire()), "{cause}");
            assert!(cause.contains("not-an-endpoint"), "{cause}");
            assert!(
                cause.contains("endpoint must start with uds: or tcp:"),
                "{cause}"
            );
            assert_ne!(cause, missing.to_string());
            match TransportError::of(transport) {
                Some(TransportError::InvalidEndpoint { detail }) => {
                    assert!(
                        transport
                            .fields()
                            .details
                            .contains(&("source", sc_error::Field::Text("not-an-endpoint".into())))
                    );
                    assert_eq!(detail, "endpoint must start with uds: or tcp:");
                }
                other => panic!("expected InvalidEndpoint, got {other:?}"),
            }
            let source = std::error::Error::source(&err).expect("source");
            let downcast = source
                .downcast_ref::<sc_error::Error>()
                .expect("downcast to shared Error");
            assert_eq!(downcast.to_json(), missing.to_json());
        }
        let error = RuntimeError::from_transport(TransportStep::Endpoint, missing);
        assert_eq!(error.kind(), RuntimeErrorKind::EndpointFailed);
        assert!(error.transport().is_some());
    }
}
