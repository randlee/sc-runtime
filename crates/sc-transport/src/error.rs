//! Typed failures for endpoint resolution, the client, and listener binding.

use crate::constants::{
    CODE_BIND, CODE_DAEMON_NOT_RUNNING, CODE_ENDPOINT_BUSY, CODE_INSTANCE_ROOT,
    CODE_INVALID_ENDPOINT, CODE_INVALID_NAME, CODE_MISSING_TCP_PORT, CODE_NOT_A_SOCKET,
    CODE_REQUEST, CODE_RESPONSE_DECODE, CODE_TIMED_OUT, CODE_UNSUPPORTED_ENDPOINT,
    MISSING_TCP_PORT_DETAIL,
};

use std::fmt;

use crate::endpoint::Endpoint;

/// Cause text chained from [`TransportError::source`].
///
/// Public functions return [`TransportError`]. This type is the `cause`
/// payload on those variants, not a second `Result` error.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TransportCause {
    message: String,
}

impl TransportCause {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Returns the cause text.
    pub fn as_str(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for TransportCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for TransportCause {}

/// Failure returned by every fallible public function in this crate.
///
/// `DaemonNotRunning` carries `code`, the endpoint, and the cause. It has no
/// suggested action, no application name, and no observability error type.
/// A later CLI maps `DAEMON.NOT_RUNNING` and chooses the action text.
/// [`TransportError::recovery`] is the next step for every variant. It is
/// not a remediation type and it does not name a daemon start command.
///
/// Each struct variant is [`non_exhaustive`]. Only `MissingTcpPort` and
/// `DaemonNotRunning` retain informational `code` fields.
/// [`TransportError::code`] is the source of truth.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransportError {
    /// `name` failed the application-name predicate.
    #[non_exhaustive]
    InvalidName {
        /// The rejected name.
        name: String,
        /// Why the name was rejected, including the allowed set.
        detail: String,
    },
    /// `source` is not valid endpoint text.
    #[non_exhaustive]
    InvalidEndpoint {
        /// The text that failed to parse.
        source: String,
        /// Why parsing failed.
        detail: String,
    },
    /// The Windows default needs `TransportConfig::tcp_port` or a `tcp:` override.
    #[non_exhaustive]
    MissingTcpPort {
        /// Informational copy of [`CODE_MISSING_TCP_PORT`]. Prefer [`TransportError::code`].
        code: &'static str,
        /// Why the default endpoint cannot be resolved.
        detail: &'static str,
    },
    /// No per-user base directory was available.
    #[non_exhaustive]
    InstanceRootUnavailable {
        /// Which location was missing.
        detail: String,
    },
    /// The endpoint refused the connection or the UDS path was missing.
    #[non_exhaustive]
    DaemonNotRunning {
        /// Informational copy of [`CODE_DAEMON_NOT_RUNNING`]. Prefer [`TransportError::code`].
        code: &'static str,
        /// The endpoint the client tried to open.
        endpoint: Endpoint,
        /// The I/O failure from the connection attempt.
        cause: TransportCause,
    },
    /// The response body could not be deserialized as `T`.
    #[non_exhaustive]
    ResponseDecode {
        /// HTTP status of the response that failed to decode.
        status: u16,
        /// The decode failure.
        cause: TransportCause,
        /// Bounded, lossy UTF-8 prefix of the body that failed to decode.
        body_preview: String,
    },
    /// The connect or request timeout elapsed.
    #[non_exhaustive]
    TimedOut {
        /// The endpoint the client was calling.
        endpoint: Endpoint,
        /// The timeout failure.
        cause: TransportCause,
    },
    /// A client failure other than a down daemon, a timeout, or a decode.
    #[non_exhaustive]
    Request {
        /// The endpoint the client was calling.
        endpoint: Endpoint,
        /// The underlying failure.
        cause: TransportCause,
    },
    /// Binding the listener failed.
    #[non_exhaustive]
    Bind {
        /// The endpoint that could not be bound.
        endpoint: Endpoint,
        /// The underlying failure.
        cause: TransportCause,
    },
    /// The UDS endpoint lock is already held.
    #[non_exhaustive]
    EndpointBusy {
        /// The endpoint whose lock is held.
        endpoint: Endpoint,
        /// Why the lock was not acquired.
        cause: TransportCause,
    },
    /// The UDS path exists and is not a socket file.
    #[non_exhaustive]
    NotASocket {
        /// The path that was left unchanged.
        endpoint: Endpoint,
        /// Why the path was rejected.
        cause: TransportCause,
    },
    /// This platform cannot bind the endpoint. UDS on non-Unix is this case.
    #[non_exhaustive]
    UnsupportedEndpoint {
        /// The endpoint that was rejected.
        endpoint: Endpoint,
        /// Why the endpoint is unsupported.
        cause: TransportCause,
    },
}

impl TransportError {
    /// Stable code for this failure.
    ///
    /// This is the source of truth. The two informational `code` fields are
    /// not read here.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidName { .. } => CODE_INVALID_NAME,
            Self::InvalidEndpoint { .. } => CODE_INVALID_ENDPOINT,
            Self::MissingTcpPort { .. } => CODE_MISSING_TCP_PORT,
            Self::InstanceRootUnavailable { .. } => CODE_INSTANCE_ROOT,
            Self::DaemonNotRunning { .. } => CODE_DAEMON_NOT_RUNNING,
            Self::ResponseDecode { .. } => CODE_RESPONSE_DECODE,
            Self::TimedOut { .. } => CODE_TIMED_OUT,
            Self::Request { .. } => CODE_REQUEST,
            Self::Bind { .. } => CODE_BIND,
            Self::EndpointBusy { .. } => CODE_ENDPOINT_BUSY,
            Self::NotASocket { .. } => CODE_NOT_A_SOCKET,
            Self::UnsupportedEndpoint { .. } => CODE_UNSUPPORTED_ENDPOINT,
        }
    }

    /// Returns the name, endpoint, source, or HTTP status associated with this error.
    /// Returns an empty string for errors without a subject.
    #[must_use]
    pub fn subject(&self) -> String {
        match self {
            Self::InvalidName { name, .. } => name.clone(),
            Self::InvalidEndpoint { source, .. } => source.clone(),
            Self::MissingTcpPort { .. } | Self::InstanceRootUnavailable { .. } => String::new(),
            Self::ResponseDecode { status, .. } => format!("http {status}"),
            Self::DaemonNotRunning { .. }
            | Self::TimedOut { .. }
            | Self::Request { .. }
            | Self::Bind { .. }
            | Self::EndpointBusy { .. }
            | Self::NotASocket { .. }
            | Self::UnsupportedEndpoint { .. } => self
                .endpoint_cause()
                .map_or_else(String::new, |(endpoint, _)| endpoint.to_string()),
        }
    }

    /// Returns the detail or cause, including a nonempty response preview.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::InvalidName { detail, .. }
            | Self::InvalidEndpoint { detail, .. }
            | Self::InstanceRootUnavailable { detail, .. } => detail.clone(),
            Self::MissingTcpPort { detail, .. } => (*detail).to_owned(),
            Self::ResponseDecode {
                cause,
                body_preview,
                ..
            } => {
                if body_preview.is_empty() {
                    cause.to_string()
                } else {
                    format!("{cause}: {body_preview}")
                }
            }
            Self::DaemonNotRunning { .. }
            | Self::TimedOut { .. }
            | Self::Request { .. }
            | Self::Bind { .. }
            | Self::EndpointBusy { .. }
            | Self::NotASocket { .. }
            | Self::UnsupportedEndpoint { .. } => self
                .endpoint_cause()
                .map_or_else(String::new, |(_, cause)| cause.to_string()),
        }
    }

    /// Renders the subject and detail without adding the stable code or recovery.
    ///
    /// Missing-port and unavailable-instance-root errors have no subject.
    /// Empty validation subjects retain their separator, as in [`fmt::Display`].
    #[must_use]
    pub fn fact_text(&self) -> String {
        match self {
            Self::MissingTcpPort { .. } | Self::InstanceRootUnavailable { .. } => self.detail(),
            Self::InvalidName { .. }
            | Self::InvalidEndpoint { .. }
            | Self::ResponseDecode { .. }
            | Self::DaemonNotRunning { .. }
            | Self::TimedOut { .. }
            | Self::Request { .. }
            | Self::Bind { .. }
            | Self::EndpointBusy { .. }
            | Self::NotASocket { .. }
            | Self::UnsupportedEndpoint { .. } => format!("{}: {}", self.subject(), self.detail()),
        }
    }

    /// Returns the recovery step for this failure.
    ///
    /// The text is the next step for the caller. It is static, it is not a
    /// `suggested_action`, and [`Self::DaemonNotRunning`] does not name a
    /// start command.
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_transport::AppName;
    ///
    /// let error = AppName::new("").expect_err("empty name");
    /// assert!(error.recovery().contains("ASCII"));
    /// assert!(error.to_string().contains(error.recovery()));
    /// ```
    pub fn recovery(&self) -> &'static str {
        match self {
            Self::InvalidName { .. } => crate::constants::INVALID_NAME_RECOVERY,
            Self::InvalidEndpoint { .. } => crate::constants::INVALID_ENDPOINT_RECOVERY,
            Self::MissingTcpPort { .. } => MISSING_TCP_PORT_DETAIL,
            Self::InstanceRootUnavailable { .. } => crate::constants::INSTANCE_ROOT_RECOVERY,
            Self::DaemonNotRunning { .. } => crate::constants::DAEMON_NOT_RUNNING_RECOVERY,
            Self::ResponseDecode { .. } => crate::constants::RESPONSE_DECODE_RECOVERY,
            Self::TimedOut { .. } => crate::constants::TIMED_OUT_RECOVERY,
            Self::Request { .. } => crate::constants::REQUEST_RECOVERY,
            Self::Bind { .. } => crate::constants::BIND_RECOVERY,
            Self::EndpointBusy { .. } => crate::constants::ENDPOINT_BUSY_RECOVERY,
            Self::NotASocket { .. } => crate::constants::NOT_A_SOCKET_RECOVERY,
            Self::UnsupportedEndpoint { .. } => crate::constants::UNSUPPORTED_ENDPOINT_RECOVERY,
        }
    }

    pub(crate) fn invalid_name(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::InvalidName {
            name: name.into(),
            detail: detail.into(),
        }
    }

    pub(crate) fn invalid_endpoint(source: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::InvalidEndpoint {
            source: source.into(),
            detail: detail.into(),
        }
    }

    #[cfg_attr(all(unix, not(test)), allow(dead_code))]
    pub(crate) fn missing_tcp_port() -> Self {
        Self::MissingTcpPort {
            code: CODE_MISSING_TCP_PORT,
            detail: crate::constants::MISSING_TCP_PORT_DETAIL,
        }
    }

    pub(crate) fn instance_root(detail: impl Into<String>) -> Self {
        Self::InstanceRootUnavailable {
            detail: detail.into(),
        }
    }

    pub(crate) fn daemon_not_running(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::DaemonNotRunning {
            code: CODE_DAEMON_NOT_RUNNING,
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    pub(crate) fn response_decode(
        status: u16,
        cause: impl Into<String>,
        body_preview: impl Into<String>,
    ) -> Self {
        Self::ResponseDecode {
            status,
            cause: TransportCause::new(cause),
            body_preview: body_preview.into(),
        }
    }

    pub(crate) fn timed_out(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::TimedOut {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    pub(crate) fn request(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::Request {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    #[cfg(feature = "server")]
    pub(crate) fn bind(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::Bind {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    /// Rejects an endpoint this platform cannot bind.
    ///
    /// Recovery tells the caller to use a `tcp:` endpoint.
    #[cfg(all(feature = "server", not(unix)))]
    pub(crate) fn unsupported_endpoint(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::UnsupportedEndpoint {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    #[cfg(feature = "server")]
    #[cfg_attr(
        windows,
        expect(
            dead_code,
            reason = "Unix endpoint-lock error. Windows bind returns UnsupportedEndpoint instead"
        )
    )]
    pub(crate) fn endpoint_busy(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::EndpointBusy {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    #[cfg(feature = "server")]
    #[cfg_attr(
        windows,
        expect(
            dead_code,
            reason = "Unix socket-path error. Windows bind returns UnsupportedEndpoint instead"
        )
    )]
    pub(crate) fn not_a_socket(endpoint: Endpoint, cause: impl Into<String>) -> Self {
        Self::NotASocket {
            endpoint,
            cause: TransportCause::new(cause),
        }
    }

    fn endpoint_cause(&self) -> Option<(&Endpoint, &TransportCause)> {
        match self {
            Self::DaemonNotRunning {
                endpoint, cause, ..
            }
            | Self::TimedOut { endpoint, cause }
            | Self::Request { endpoint, cause }
            | Self::Bind { endpoint, cause }
            | Self::EndpointBusy { endpoint, cause }
            | Self::NotASocket { endpoint, cause }
            | Self::UnsupportedEndpoint { endpoint, cause } => Some((endpoint, cause)),
            Self::InvalidName { .. }
            | Self::InvalidEndpoint { .. }
            | Self::MissingTcpPort { .. }
            | Self::InstanceRootUnavailable { .. }
            | Self::ResponseDecode { .. } => None,
        }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fact = format!("{}: {}", self.code(), self.fact_text());
        let recovery = self.recovery();
        if fact.contains(recovery) {
            f.write_str(&fact)
        } else {
            write!(f, "{fact}; {recovery}")
        }
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        let cause = match self {
            Self::ResponseDecode { cause, .. } => Some(cause),
            Self::InvalidName { .. }
            | Self::InvalidEndpoint { .. }
            | Self::MissingTcpPort { .. }
            | Self::InstanceRootUnavailable { .. }
            | Self::DaemonNotRunning { .. }
            | Self::TimedOut { .. }
            | Self::Request { .. }
            | Self::Bind { .. }
            | Self::EndpointBusy { .. }
            | Self::NotASocket { .. }
            | Self::UnsupportedEndpoint { .. } => self.endpoint_cause().map(|(_, cause)| cause),
        };
        cause.map(|cause| cause as &(dyn std::error::Error + 'static))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn display_matches_code_subject_detail() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().unwrap());
        let cases = [
            (
                TransportError::invalid_name("bad name", "bad name detail"),
                "bad name",
                "bad name detail",
                None,
            ),
            (
                TransportError::invalid_endpoint("bad source", "bad endpoint detail"),
                "bad source",
                "bad endpoint detail",
                None,
            ),
            (
                TransportError::missing_tcp_port(),
                "",
                crate::constants::MISSING_TCP_PORT_DETAIL,
                None,
            ),
            (
                TransportError::instance_root("missing root"),
                "",
                "missing root",
                None,
            ),
            (
                TransportError::daemon_not_running(endpoint.clone(), "down"),
                "tcp:127.0.0.1:9",
                "down",
                Some("down"),
            ),
            (
                TransportError::response_decode(500, "decode", "preview"),
                "http 500",
                "decode: preview",
                Some("decode"),
            ),
            (
                TransportError::timed_out(endpoint.clone(), "timeout"),
                "tcp:127.0.0.1:9",
                "timeout",
                Some("timeout"),
            ),
            (
                TransportError::request(endpoint.clone(), "request"),
                "tcp:127.0.0.1:9",
                "request",
                Some("request"),
            ),
            (
                TransportError::Bind {
                    endpoint: endpoint.clone(),
                    cause: TransportCause::new("bind"),
                },
                "tcp:127.0.0.1:9",
                "bind",
                Some("bind"),
            ),
            (
                TransportError::EndpointBusy {
                    endpoint: endpoint.clone(),
                    cause: TransportCause::new("busy"),
                },
                "tcp:127.0.0.1:9",
                "busy",
                Some("busy"),
            ),
            (
                TransportError::NotASocket {
                    endpoint: endpoint.clone(),
                    cause: TransportCause::new("not socket"),
                },
                "tcp:127.0.0.1:9",
                "not socket",
                Some("not socket"),
            ),
            (
                TransportError::UnsupportedEndpoint {
                    endpoint,
                    cause: TransportCause::new("unsupported"),
                },
                "tcp:127.0.0.1:9",
                "unsupported",
                Some("unsupported"),
            ),
        ];
        for (error, subject, detail, cause) in cases {
            assert_eq!(
                Error::source(&error).map(ToString::to_string).as_deref(),
                cause
            );
            assert_eq!(error.subject(), subject);
            assert_eq!(error.detail(), detail);
            let mut expected = if subject.is_empty() {
                format!("{}: {detail}", error.code())
            } else {
                format!("{}: {subject}: {detail}", error.code())
            };
            assert_eq!(format!("{}: {}", error.code(), error.fact_text()), expected);
            if !expected.contains(error.recovery()) {
                expected.push_str("; ");
                expected.push_str(error.recovery());
            }
            assert_eq!(error.to_string(), expected);
        }
        let empty = TransportError::response_decode(404, "decode", "");
        assert_eq!(empty.detail(), "decode");
        assert_eq!(
            empty.to_string(),
            format!("{}: http 404: decode; {}", empty.code(), empty.recovery())
        );
        let empty_name = TransportError::invalid_name("", "empty");
        assert_eq!(
            empty_name.to_string(),
            format!("{}: : empty; {}", empty_name.code(), empty_name.recovery())
        );
    }

    #[test]
    fn empty_validation_subjects_keep_the_separator() {
        let cases = [
            (
                TransportError::invalid_name("", "empty"),
                "APP.INVALID_NAME: : empty; Use 1 to 64 bytes of ASCII letters, digits, '-', and '_'.",
            ),
            (
                TransportError::invalid_endpoint("", "empty"),
                "TRANSPORT.INVALID_ENDPOINT: : empty; Use uds:<path> or tcp:<socket-addr>.",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.fact_text(), ": empty");
            assert_eq!(error.to_string(), expected);
        }
    }

    #[test]
    fn daemon_not_running_has_code_endpoint_and_cause_only() {
        let endpoint = Endpoint::Uds(PathBuf::from("daemon.sock"));
        let err = TransportError::daemon_not_running(endpoint.clone(), "connection refused");
        match &err {
            TransportError::DaemonNotRunning {
                code,
                endpoint: got,
                cause,
            } => {
                assert_eq!(*code, CODE_DAEMON_NOT_RUNNING);
                assert_eq!(got, &endpoint);
                assert_eq!(cause.as_str(), "connection refused");
            }
            other => panic!("unexpected {other:?}"),
        }
        let rendered = format!("{err:?}");
        assert!(!rendered.contains("suggested_action"));
        assert_eq!(
            Error::source(&err).map(ToString::to_string).as_deref(),
            Some("connection refused")
        );
    }

    #[test]
    fn missing_tcp_port_explains_recovery() {
        let err = TransportError::missing_tcp_port();
        assert_eq!(err.code(), CODE_MISSING_TCP_PORT);
        assert!(err.recovery().contains("tcp_port"), "{}", err.recovery());
        assert!(err.to_string().contains(err.recovery()), "{err}");
        assert!(Error::source(&err).is_none());
    }

    #[test]
    fn recovery_text_is_displayed_for_key_variants() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().unwrap());
        let cases = [
            TransportError::invalid_name("my app", "name contains ' '"),
            TransportError::invalid_endpoint("http://x", "endpoint must start with uds: or tcp:"),
            TransportError::missing_tcp_port(),
            TransportError::instance_root("HOME is unset"),
            TransportError::daemon_not_running(endpoint.clone(), "connection refused"),
            TransportError::response_decode(500, "expected object", "{\"err\":true}"),
            TransportError::timed_out(endpoint.clone(), "timed out"),
            TransportError::request(endpoint.clone(), "not a socket directory"),
            TransportError::Bind {
                endpoint: endpoint.clone(),
                cause: TransportCause::new("address already in use"),
            },
            TransportError::EndpointBusy {
                endpoint: endpoint.clone(),
                cause: TransportCause::new("lock held"),
            },
            TransportError::NotASocket {
                endpoint: endpoint.clone(),
                cause: TransportCause::new("regular file"),
            },
            TransportError::UnsupportedEndpoint {
                endpoint,
                cause: TransportCause::new("UDS endpoints are not supported on this platform"),
            },
        ];
        for err in cases {
            let recovery = err.recovery();
            assert!(!recovery.is_empty(), "{err:?}");
            assert!(
                err.to_string().contains(recovery),
                "display missing recovery for {err:?}: {err}"
            );
            assert!(
                !recovery.contains("daemon start"),
                "recovery must not name a start command: {recovery}"
            );
            assert!(
                !recovery.contains("suggested_action"),
                "recovery is not a suggested_action field: {recovery}"
            );
        }

        let invalid = TransportError::invalid_name("", "name is empty");
        assert!(
            invalid.recovery().contains("ASCII"),
            "{}",
            invalid.recovery()
        );
        let endpoint_err = TransportError::invalid_endpoint("", "endpoint text is empty");
        assert!(
            endpoint_err.recovery().contains("uds:"),
            "{}",
            endpoint_err.recovery()
        );
        let down = TransportError::daemon_not_running(
            Endpoint::Uds(PathBuf::from("daemon.sock")),
            "connection refused",
        );
        assert!(down.recovery().contains("listener"), "{}", down.recovery());
        let root = TransportError::instance_root("missing");
        assert!(
            root.recovery().contains("XDG_RUNTIME_DIR"),
            "{}",
            root.recovery()
        );
        assert!(
            root.recovery().contains("LOCALAPPDATA"),
            "{}",
            root.recovery()
        );
        let unsupported = TransportError::UnsupportedEndpoint {
            endpoint: Endpoint::Uds(PathBuf::from("daemon.sock")),
            cause: TransportCause::new("UDS endpoints are not supported on this platform"),
        };
        assert_eq!(unsupported.code(), CODE_UNSUPPORTED_ENDPOINT);
        assert!(
            unsupported.recovery().contains("tcp:"),
            "{}",
            unsupported.recovery()
        );
    }
}
