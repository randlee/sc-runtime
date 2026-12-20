//! Fixed envelope protocol data and server recovery text.

#[cfg(feature = "schema")]
use crate::ErrorKind;

#[cfg(feature = "server")]
pub(crate) const MCP_APP_EXTENSION: &str = "io.modelcontextprotocol/ui";

#[cfg(feature = "schema")]
pub(crate) const OP_ERROR_KEYS: [&str; 5] =
    ["kind", "code", "message", "details", "suggested_action"];
#[cfg(feature = "schema")]
pub(crate) const ENVELOPE_KEYS: [&str; 4] = ["version", "ok", "data", "error"];

/// Detail key that carries a not-recoverable justification on the wire.
pub(crate) const JUSTIFICATION_KEY: &str = "justification";

#[cfg(feature = "schema")]
pub(crate) const ALL_KINDS: &[ErrorKind] = &[
    ErrorKind::InvalidInput,
    ErrorKind::NotFound,
    ErrorKind::Conflict,
    ErrorKind::Unavailable,
    ErrorKind::Internal,
];

/// Envelope contract version written by constructors in this crate.
///
/// Deserialization keeps the version string from the input instead of
/// replacing it with this constant.
pub const ENVELOPE_VERSION: &str = "1";

/// Stable code for an envelope whose `ok` flag disagrees with `data` or
/// `error`, or whose object is missing a required key.
pub const DISCRIMINANT_CODE: &str = "ENVELOPE.DISCRIMINANT";

/// Stable code for invalid operation input.
pub const CODE_INPUT_INVALID: &str = "INPUT.INVALID";

/// Stable code for an operation registration name or tool collision.
pub const DUPLICATE_NAME_CODE: &str = "OPS.DUPLICATE_NAME";

#[cfg(feature = "server")]
pub(crate) const SERIALIZATION_MESSAGE: &str = "response envelope could not be serialized";

#[cfg(feature = "server")]
pub(crate) const SERIALIZATION_FAILURE_BODY: &[u8] = br#"{"version":"1","ok":false,"data":null,"error":{"kind":"internal","code":"ENVELOPE.SERIALIZATION","message":"response envelope could not be serialized","details":null,"suggested_action":null}}"#;

/// Stable code for a payload whose `Serialize` implementation fails.
pub const SERIALIZATION_CODE: &str = "ENVELOPE.SERIALIZATION";

#[cfg(feature = "server")]
/// Wire `suggested_action` for [`SERIALIZATION_CODE`].
///
pub(crate) const SERIALIZATION_RECOVERY: &str = "Return a payload that serializes to JSON. The HTTP edge responds 500 with this code and does not panic. The MCP edge returns rmcp ErrorData internal error carrying this code and does not panic.";

#[cfg(feature = "schema")]
pub(crate) fn openapi_object(schema: serde_json::Value) -> utoipa::openapi::schema::Object {
    use utoipa::openapi::schema::{ObjectBuilder, Type};

    serde_json::from_value(schema).unwrap_or_else(|error| {
        ObjectBuilder::new()
            .schema_type(Type::Null)
            .description(Some(format!("Invalid sc-command wire schema: {error}")))
            .build()
    })
}

#[cfg(all(test, feature = "schema"))]
mod tests {
    use super::{ENVELOPE_KEYS, OP_ERROR_KEYS};
    use crate::{Envelope, OpError};
    use utoipa::{PartialSchema, ToSchema};

    #[test]
    fn schema_required_lists_match_decoder_keys() {
        let error_json = serde_json::to_value(schemars::schema_for!(OpError)).unwrap();
        let error_openapi = serde_json::to_value(OpError::schema()).unwrap();
        let error_keys = serde_json::json!(OP_ERROR_KEYS);
        assert_eq!(error_json["required"], error_keys);
        assert_eq!(error_openapi["required"], error_keys);

        let envelope_json = serde_json::to_value(schemars::schema_for!(Envelope<String>)).unwrap();
        let mut components = Vec::new();
        Envelope::<String>::schemas(&mut components);
        let envelope_openapi = serde_json::to_value(
            components
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>(),
        )
        .unwrap();
        let envelope_keys = serde_json::json!(ENVELOPE_KEYS);
        for index in 0..2 {
            assert_eq!(envelope_json["oneOf"][index]["required"], envelope_keys);
        }
        for name in ["EnvelopeSuccess_String", "EnvelopeFailure"] {
            assert_eq!(envelope_openapi[name]["required"], envelope_keys);
        }
    }
}
