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
    Map::from_iter([
        ("type".into(), json!("object")),
        (
            "required".into(),
            json!([
                "schema", "code", "class", "severity", "message", "details", "hints", "cause"
            ]),
        ),
        (
            "properties".into(),
            json!({
                "schema": {"type": "string", "enum": ["sc-error/1"]},
                "code": {"type": "string"},
                "class": {"type": "string"},
                "severity": {"type": "string", "enum": ["error", "warning", "info"]},
                "message": {"type": "string"},
                "details": {"type": "object"},
                "hints": {"type": "array", "items": {"type": "string"}},
                "cause": {"type": "array", "items": {"anyOf": cause_item_alternatives(&self_ref)}}
            }),
        ),
    ])
}

impl schemars::JsonSchema for ScError {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ScError".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        // Refer to the current definition without invoking its generator again.
        let path = generator
            .settings()
            .definitions_path
            .trim_start_matches('#')
            .trim_end_matches('/');
        sc_error_schema(json!({"$ref": format!("#{path}/ScError")})).into()
    }
}

impl utoipa::PartialSchema for ScError {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        crate::envelope::openapi_object(sc_error_schema(json!({"$ref": SELF_REF})).into()).into()
    }
}

impl utoipa::ToSchema for ScError {}
