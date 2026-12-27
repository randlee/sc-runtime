//! Schema-only `ScError` component for the sc-error/1 document (prototype P4).
//!
//! `ErrorDocument` lives in sc-error-http, which has no schemars or utoipa, so
//! this marker type hand-writes the schema. The component references itself
//! through `cause`.

use serde_json::{Map, Value, json};

pub(crate) struct ScError;

const SELF_REF: &str = "#/components/schemas/ScError";

// The second alternative is closed (`additionalProperties: false`) so a nested
// document, which also has `message`, matches only the `$ref` branch. error-1.json
// uses `not: {required: [schema]}` instead, but utoipa 6 drops `not` when it
// converts a schema value, and rejects boolean property schemas.
fn cause_item_alternatives(self_ref: &Value) -> Value {
    json!([
        self_ref,
        {"type": "object", "required": ["message"], "additionalProperties": false, "properties": {
            "message": {"type": "string"},
            "kind": {"type": "string"},
            "os_error": {"type": ["integer", "null"]}
        }}
    ])
}

fn sc_error_schema(self_ref: Value) -> Map<String, Value> {
    match json!({
        "type": "object",
        "required": ["schema", "code", "class", "severity", "message", "details", "hints", "cause"],
        "properties": {
            "schema": {"type": "string", "enum": ["sc-error/1"]},
            "code": {"type": "string"},
            "class": {"type": "string"},
            "severity": {"type": "string", "enum": ["error", "warning", "info"]},
            "message": {"type": "string"},
            "details": {"type": "object", "additionalProperties": true},
            "hints": {"type": "array", "items": {"type": "string"}},
            "cause": {"type": "array", "items": {"anyOf": cause_item_alternatives(&self_ref)}}
        }
    }) {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl schemars::JsonSchema for ScError {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ScError".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        // Recursive: the generator hands back a `$ref` to this definition.
        sc_error_schema(generator.subschema_for::<ScError>().to_value()).into()
    }
}

impl utoipa::PartialSchema for ScError {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        crate::envelope::openapi_object(sc_error_schema(json!({"$ref": SELF_REF})).into()).into()
    }
}

impl utoipa::ToSchema for ScError {}
