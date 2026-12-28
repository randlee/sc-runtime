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
    (sc_error::standard::ARGUMENT, 400),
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
            let data = failure_data(&document);
            McpError::internal_error("response envelope could not be serialized", data)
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
            Err(error) => {
                let failure = Envelope::<()>::failure(serialization_document(&error));
                json_response(StatusCode::INTERNAL_SERVER_ERROR, failure_body(&failure))
            }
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

// Last resort if serializing the error document itself fails. [REQ-CMD-0023]
const SERIALIZATION_FAILURE_BODY: &[u8] = br#"{"version":"1","ok":false,"data":null,"error":{"schema":"sc-error/1","code":"ENVELOPE.SERIALIZATION","class":"INTERNAL","severity":"error","message":"the response payload could not be serialized to JSON","details":{},"hints":["Return a payload that serializes to JSON."],"cause":[]}}"#;

fn failure_body(failure: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(failure).unwrap_or_else(|_| SERIALIZATION_FAILURE_BODY.to_vec())
}

fn failure_data(document: &impl Serialize) -> Option<serde_json::Value> {
    serde_json::to_value(document).ok().or_else(|| {
        let mut body: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(SERIALIZATION_FAILURE_BODY).ok()?;
        body.remove("error")
    })
}

#[cfg(test)]
mod tests {
    use super::{Envelope, ErrorDocument, STATUS, codes, failure_body, failure_data};

    // REQ-CMD-0023
    #[test]
    fn static_serialization_failure_preserves_the_wire_contract() {
        // JSON cannot encode a tuple as a map key.
        let invalid = std::collections::BTreeMap::from([((1, 2), true)]);
        let bytes = failure_body(&invalid);
        let envelope: Envelope<()> = serde_json::from_slice(&bytes).expect("failure envelope");
        assert_eq!(envelope.version(), crate::ENVELOPE_VERSION);
        let document = envelope.into_result().expect_err("failure");
        assert_eq!(document.code, "ENVELOPE.SERIALIZATION");
        assert_eq!(document.class, "INTERNAL");
        assert_eq!(document.schema, "sc-error/1");
        let expected = ErrorDocument::from(&codes::envelope_serialization());
        assert_eq!(
            failure_data(&invalid).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(
            bytes,
            serde_json::to_vec(&Envelope::<()>::failure(expected)).unwrap()
        );
    }

    // REQ-CMD-0022
    #[test]
    fn exactly_six_http_status_mappings() {
        let expected = [
            (sc_error::standard::ARGUMENT, 400),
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

    #[test]
    fn standard_argument_failures_are_bad_requests() {
        use axum::response::IntoResponse;
        let error = sc_error::standard::err_argument("name", "nonempty", "empty");
        let response = crate::Envelope::from(Err::<(), _>(error)).into_response();
        assert_eq!(response.status(), axum::http::StatusCode::BAD_REQUEST);
    }
}
