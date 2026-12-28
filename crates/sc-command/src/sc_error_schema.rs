//! Schema-only `ScError` component for the sc-error/1 document (prototype P4).
//!
//! `ErrorDocument` lives in sc-error-http, which has no schemars or utoipa, so
//! this marker type projects the canonical schema. The component references
//! itself through `cause`.

use serde_json::{Map, Value, json};

pub(crate) struct ScError;

const SELF_REF: &str = "#/components/schemas/ScError";

// D51: utoipa drops `not`, so close the foreign-cause branch instead.
fn sc_error_schema(self_ref: Value) -> Map<String, Value> {
    let mut schema: Map<String, Value> = serde_json::from_str(sc_error::ERROR_SCHEMA).expect(
        "sc_error::ERROR_SCHEMA is valid JSON; see test canonical_error_schema_is_valid_and_identifies_v1",
    );
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        // Utoipa has no `const`; a one-item enum preserves the same constraint.
        if let Some(Value::Object(marker)) = properties.get_mut("schema")
            && let Some(value) = marker.remove("const")
        {
            marker.insert("enum".into(), Value::Array(vec![value]));
            marker.insert("type".into(), Value::String("string".into()));
        }
        // Utoipa requires explicit types for enum-valued schemas.
        if let Some(Value::Object(severity)) = properties.get_mut("severity") {
            severity.insert("type".into(), Value::String("string".into()));
        }
        // Explicitly express JSON Schema's default for OpenAPI type generators.
        if let Some(Value::Object(details)) = properties.get_mut("details") {
            details.insert("additionalProperties".into(), Value::Bool(true));
        }
        if let Some(Value::Object(cause)) = properties.get_mut("cause")
            && let Some(Value::Object(items)) = cause.get_mut("items")
            && let Some(Value::Array(alternatives)) = items.get_mut("anyOf")
        {
            if let Some(reference) = alternatives.first_mut() {
                *reference = self_ref;
            }
            if let Some(Value::Object(foreign)) = alternatives.get_mut(1) {
                foreign.remove("not");
                foreign.insert("additionalProperties".into(), Value::Bool(false));
            }
        }
    }
    schema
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

#[cfg(test)]
mod tests {
    #[test]
    fn canonical_error_schema_is_valid_and_identifies_v1() {
        let schema: serde_json::Value = serde_json::from_str(sc_error::ERROR_SCHEMA).unwrap();
        assert!(schema.as_object().is_some());
        assert!(schema["properties"]["severity"].is_object());
        assert!(schema["properties"]["details"].is_object());
        assert_eq!(schema["properties"]["schema"]["const"], "sc-error/1");
        assert_eq!(
            schema["properties"]["cause"]["items"]["anyOf"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            schema["properties"]["cause"]["items"]["anyOf"][0]["$ref"],
            "#"
        );
        assert!(schema["properties"]["cause"]["items"]["anyOf"][1]["not"].is_object());
    }
}
