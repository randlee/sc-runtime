//! HTTP and MCP conversions. Compiled only with feature `server`.

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use sc_error::Error;
use serde::Serialize;

use crate::{Envelope, ErrorDocument, codes};

/// rmcp tool error, also called `ErrorData` by rmcp.
pub type McpError = ErrorData;

/// Class-to-status mapping used by sc-command's HTTP adapter.
pub(crate) const STATUS: &sc_error_http::StatusTable = &[
    (codes::INVALID_INPUT, 400),
    (codes::NOT_FOUND, 404),
    (codes::CONFLICT, 409),
    (codes::UNAVAILABLE, 503),
    (codes::INTERNAL, 500),
];

mod seal {
    pub trait Seal {}
}

/// Converts handler results into an rmcp tool result.
///
/// ```
/// use sc_command::IntoMcp;
/// let result = Ok::<_, sc_error::Error>("ready").into_mcp().unwrap();
/// assert_ne!(result.is_error, Some(true));
/// ```
pub trait IntoMcp: seal::Seal + Sized {
    /// Converts this result into an rmcp tool result that carries the envelope.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the envelope cannot be serialized.
    fn into_mcp(self) -> Result<CallToolResult, McpError>;
}

impl<T: Serialize> seal::Seal for Result<T, Error> {}

impl<T: Serialize> IntoMcp for Result<T, Error> {
    fn into_mcp(self) -> Result<CallToolResult, McpError> {
        let envelope = Envelope::from(self);
        let failed = !envelope.is_ok();
        let value = serde_json::to_value(&envelope).map_err(|source| {
            let document = serialization_document(&source);
            let data = serde_json::to_value(document).unwrap_or(serde_json::Value::Null);
            McpError::internal_error("response envelope could not be serialized", Some(data))
        })?;
        let result = if failed {
            CallToolResult::structured_error(value)
        } else {
            CallToolResult::structured(value)
        };
        Ok(result)
    }
}

impl<T: Serialize> IntoResponse for Envelope<T> {
    fn into_response(self) -> Response {
        let status = match &self {
            Envelope::Success { .. } => StatusCode::OK,
            Envelope::Failure { error, .. } => {
                status_code(sc_error_http::status_for_class(&error.class, STATUS))
            }
        };
        match serde_json::to_vec(&self) {
            Ok(body) => json_response(status, body),
            Err(error) => json_response(StatusCode::INTERNAL_SERVER_ERROR, failure_body(&error)),
        }
    }
}

fn status_code(code: u16) -> StatusCode {
    StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

fn json_response(status: StatusCode, body: Vec<u8>) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn serialization_document(source: &serde_json::Error) -> ErrorDocument {
    let error =
        codes::envelope_serialization().with_source(std::io::Error::other(source.to_string()));
    ErrorDocument::from(&error)
}

fn failure_body(source: &serde_json::Error) -> Vec<u8> {
    serde_json::to_vec(&Envelope::<()>::failure(serialization_document(source)))
        .unwrap_or_else(|_| crate::constants::SERIALIZATION_FAILURE_BODY.to_vec())
}

#[cfg(test)]
#[test]
fn static_serialization_failure_preserves_the_wire_contract() {
    let envelope: Envelope<()> =
        serde_json::from_slice(crate::constants::SERIALIZATION_FAILURE_BODY).expect("static body");
    assert_eq!(envelope.version(), crate::ENVELOPE_VERSION);
    let document = envelope.into_result().expect_err("failure envelope");
    assert_eq!(document.code, "ENVELOPE.SERIALIZATION");
    assert_eq!(document.class, "INTERNAL");
    assert_eq!(document.schema, "sc-error/1");
    let expected = Envelope::<()>::failure(ErrorDocument::from(&codes::envelope_serialization()));
    let expected = serde_json::to_vec(&expected).expect("serialize declared document");
    assert_eq!(crate::constants::SERIALIZATION_FAILURE_BODY, expected);
}

// REQ-CMD-0022
#[test]
fn exactly_five_http_status_mappings() {
    let expected = [
        (codes::INVALID_INPUT, 400),
        (codes::NOT_FOUND, 404),
        (codes::CONFLICT, 409),
        (codes::UNAVAILABLE, 503),
        (codes::INTERNAL, 500),
    ];
    assert_eq!(STATUS.len(), expected.len());
    for row in expected {
        assert!(STATUS.contains(&row));
    }
}
