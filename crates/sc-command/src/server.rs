//! HTTP and MCP conversions. Compiled only with feature `server`.

use crate::constants::{SERIALIZATION_FAILURE_BODY, SERIALIZATION_MESSAGE, SERIALIZATION_RECOVERY};

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rmcp::ErrorData;
use rmcp::model::CallToolResult;
use serde::Serialize;

use crate::{Envelope, ErrorKind, OpError, SERIALIZATION_CODE};

/// rmcp tool error.
///
/// rmcp 3.7 names this type [`ErrorData`]. Tool handlers import that type as
/// `McpError`. This alias is the name used by [`IntoMcp::into_mcp`].
pub type McpError = ErrorData;

mod seal {
    pub trait Seal {}
}

/// Converts `Result<T, OpError>` into an rmcp tool result.
///
/// This trait is sealed by a private supertrait. The only implementation is
/// `Result<T, OpError>`. Downstream crates can call
/// [`into_mcp`](Self::into_mcp) and cannot implement the trait.
///
/// Dispatch is static. `into_mcp` takes `self` by value and the trait requires
/// `Sized`, so `dyn IntoMcp` is not a supported API.
///
/// An [`OpError`] becomes `Ok(CallToolResult)` with `is_error` set. It does
/// not become `Err(McpError)`. `Err` is reserved for a payload that fails to
/// serialize; that error is rmcp's internal error and carries
/// [`SERIALIZATION_CODE`].
///
/// # Examples
///
/// ```
/// use sc_command::IntoMcp;
///
/// let result: Result<&str, sc_command::OpError> = Ok("ready");
/// let tool = result.into_mcp()?;
/// assert_ne!(tool.is_error, Some(true));
/// # Ok::<(), sc_command::McpError>(())
/// ```
///
/// ```compile_fail
/// struct Rogue;
/// impl sc_command::IntoMcp for Rogue {
///     fn into_mcp(self) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
///         Ok(rmcp::model::CallToolResult::default())
///     }
/// }
/// ```
///
/// ```compile_fail
/// fn refuses_dyn(_: &dyn sc_command::IntoMcp) {}
/// ```
pub trait IntoMcp: seal::Seal + Sized {
    /// Converts this result into an rmcp tool result that carries the envelope.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the envelope cannot be serialized. An
    /// [`OpError`] is not an error of this function; it is a tool result with
    /// `is_error` set.
    fn into_mcp(self) -> Result<CallToolResult, McpError>;
}

impl<T> seal::Seal for Result<T, OpError> where T: Serialize {}

impl<T> IntoMcp for Result<T, OpError>
where
    T: Serialize,
{
    fn into_mcp(self) -> Result<CallToolResult, McpError> {
        let envelope = Envelope::from(self);
        let failed = !envelope.is_ok();
        let value = serde_json::to_value(&envelope).map_err(|error| {
            McpError::internal_error(
                SERIALIZATION_MESSAGE,
                Some(serde_json::json!({
                    "code": SERIALIZATION_CODE,
                    "cause": error.to_string(),
                })),
            )
        })?;
        let result = if failed {
            CallToolResult::structured_error(value)
        } else {
            CallToolResult::structured(value)
        };
        Ok(result)
    }
}

impl<T> IntoResponse for Envelope<T>
where
    T: Serialize,
{
    fn into_response(self) -> Response {
        let status = match &self {
            Envelope::Success { .. } => StatusCode::OK,
            Envelope::Failure { error, .. } => status_code(error.kind),
        };
        match serde_json::to_vec(&self) {
            Ok(body) => json_response(status, body),
            Err(error) => json_response(StatusCode::INTERNAL_SERVER_ERROR, failure_body(&error)),
        }
    }
}

fn status_code(kind: ErrorKind) -> StatusCode {
    StatusCode::from_u16(kind.http_status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

fn json_response(status: StatusCode, body: Vec<u8>) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn failure_body(error: &serde_json::Error) -> Vec<u8> {
    let error = OpError::from_code(
        ErrorKind::Internal,
        SERIALIZATION_CODE,
        SERIALIZATION_MESSAGE,
    )
    .with_details(serde_json::json!({ "cause": error.to_string() }))
    .with_suggestion(SERIALIZATION_RECOVERY);
    serde_json::to_vec(&Envelope::<()>::failure(error))
        .unwrap_or_else(|_| SERIALIZATION_FAILURE_BODY.to_vec())
}

#[cfg(test)]
#[test]
fn static_serialization_failure_preserves_the_wire_contract() {
    let envelope: Envelope<()> = serde_json::from_slice(SERIALIZATION_FAILURE_BODY).unwrap();
    assert_eq!(envelope.version(), crate::ENVELOPE_VERSION);
    let error = envelope.into_result().unwrap_err();
    assert_eq!(error.kind, ErrorKind::Internal);
    assert_eq!(error.code.as_str(), SERIALIZATION_CODE);
    assert_eq!(error.message, SERIALIZATION_MESSAGE);
}
