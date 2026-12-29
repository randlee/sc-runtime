//! Source attachment for generated transport codes. [ADR-TRN-0001, D2, D68]

pub(crate) use crate::codes::TransportError;
use crate::{codes, endpoint::Endpoint};
use sc_error::Error;
use std::fmt;

/// Cause text attached to the shared error source. [ADR-TRN-0001, D68]
///
/// Public functions return `sc_error::Error`. This source is not a second
/// `Result` error and is never a generated variant field.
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

/// Formats the cause for runtime and desktop diagnostics. The caller supplies
/// the endpoint separately. Decode failures identify the HTTP response.
pub fn cause_text(error: &Error) -> String {
    use TransportError::{InvalidEndpoint, InvalidName, ResponseDecode};
    match (TransportError::of(error), std::error::Error::source(error)) {
        (
            Some(ResponseDecode {
                status,
                body_preview,
            }),
            Some(source),
        ) => {
            let separator = if body_preview.is_empty() { "" } else { ": " };
            format!("http {status}: {source}{separator}{body_preview}")
        }
        (Some(InvalidName { detail, .. } | InvalidEndpoint { detail }), _) => detail.to_owned(),
        (_, Some(source)) => source.to_string(),
        (_, None) => error.message().into_owned(),
    }
}

impl TransportError<'_> {
    pub(crate) fn invalid_name(name: impl Into<String>, detail: impl Into<String>) -> Error {
        let name = name.into();
        let detail = detail.into();
        codes::invalid_name(&name, &detail)
            .with_field("name", name)
            .with_field("detail", detail)
    }

    pub(crate) fn invalid_endpoint(source: impl Into<String>, detail: impl Into<String>) -> Error {
        let detail = detail.into();
        codes::invalid_endpoint(&detail)
            .with_field("detail", detail.clone())
            .with_field("source", source.into())
            .with_source(TransportCause::new(detail))
    }

    #[cfg_attr(
        all(unix, not(test)),
        expect(dead_code, reason = "Windows default endpoint error")
    )]
    pub(crate) fn missing_tcp_port() -> Error {
        codes::missing_tcp_port(crate::constants::MISSING_TCP_PORT_DETAIL)
            .with_field("detail", crate::constants::MISSING_TCP_PORT_DETAIL)
    }

    pub(crate) fn instance_root(detail: impl Into<String>) -> Error {
        let detail = detail.into();
        codes::instance_root_unavailable(&detail).with_field("detail", detail)
    }

    pub(crate) fn response_decode(
        status: u16,
        cause: impl Into<String>,
        body_preview: impl Into<String>,
    ) -> Error {
        let body_preview = body_preview.into();
        codes::response_decode(u32::from(status), &body_preview)
            .with_field("body_preview", body_preview)
            .with_source(TransportCause::new(cause))
    }

    pub(crate) fn daemon_not_running(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::daemon_not_running(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }

    pub(crate) fn timed_out(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::timed_out(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }

    pub(crate) fn request(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::request(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }

    #[cfg(feature = "server")]
    pub(crate) fn bind(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::bind(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }

    #[cfg(all(feature = "server", not(unix)))]
    pub(crate) fn unsupported_endpoint(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::unsupported_endpoint(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }
}

// Socket-path errors belong to the Unix listener implementation.
#[cfg(all(feature = "server", unix))]
impl TransportError<'_> {
    pub(crate) fn endpoint_busy(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::endpoint_busy(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }

    pub(crate) fn not_a_socket(endpoint: Endpoint, cause: impl Into<String>) -> Error {
        let endpoint = endpoint.to_string();
        codes::not_a_socket(&endpoint)
            .with_field("endpoint", endpoint)
            .with_source(TransportCause::new(cause))
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
