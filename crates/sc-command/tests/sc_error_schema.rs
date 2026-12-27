//! P4: the recursive `ScError` component, deterministic and valid against real documents.

use sc_command::Envelope;
use sc_error::Error;
use sc_error_http::ErrorDocument;
use serde_json::{Value, json};
use utoipa::ToSchema;

#[expect(dead_code, reason = "main is the example entry point")]
#[path = "../examples/envelope_openapi.rs"]
mod example;

fn nested_document() -> Value {
    let inner = Error::io(
        std::path::Path::new("/tmp/x"),
        std::io::Error::other("disk gone"),
    );
    let outer = Error::internal("outer")
        .with_field("context", "detail")
        .with_source(inner)
        .with_hint("retry");
    let doc = ErrorDocument::from(&outer);
    assert_eq!(
        doc.cause[0]["schema"], "sc-error/1",
        "nested error is a full document"
    );
    assert_eq!(doc.cause[0]["cause"][0]["kind"], "Other", "io cause");
    serde_json::to_value(doc).unwrap()
}

fn failure(error: Value) -> Value {
    json!({"version": "1", "ok": false, "data": null, "error": error})
}

#[test]
fn openapi_component_refs_itself_and_is_byte_identical_across_runs() {
    let first = example::document();
    assert_eq!(first, example::document());
    let document: Value = serde_json::from_str(&first).unwrap();
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert_eq!(
        schemas.keys().map(String::as_str).collect::<Vec<_>>(),
        ["Envelope", "EnvelopeFailure", "EnvelopeSuccess", "ScError"]
    );
    assert_eq!(
        schemas["ScError"]["properties"]["details"]["additionalProperties"],
        true
    );
    assert_eq!(
        schemas["EnvelopeFailure"]["properties"]["error"]["$ref"],
        "#/components/schemas/ScError"
    );
    assert_eq!(
        schemas["ScError"]["properties"]["cause"]["items"]["anyOf"][0]["$ref"],
        "#/components/schemas/ScError"
    );
    // Two independent generator runs through the utoipa path agree as well.
    let mut a = Vec::new();
    let mut b = Vec::new();
    Envelope::<String>::schemas(&mut a);
    Envelope::<String>::schemas(&mut b);
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
}

#[test]
fn openapi_schema_accepts_real_nested_documents_and_rejects_bad_ones() {
    let document: Value = serde_json::from_str(&example::document()).unwrap();
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$ref": "#/components/schemas/EnvelopeFailure",
        "components": document["components"]
    });
    let validator = jsonschema::validator_for(&schema).unwrap();
    validator
        .validate(&failure(nested_document()))
        .expect("real document is valid");

    let mut missing = nested_document();
    missing.as_object_mut().unwrap().remove("hints");
    assert!(validator.validate(&failure(missing)).is_err());
    let mut bad_nested = nested_document();
    bad_nested["cause"][0]
        .as_object_mut()
        .unwrap()
        .remove("code");
    assert!(
        validator.validate(&failure(bad_nested)).is_err(),
        "nested doc is checked recursively"
    );
    let mut bad_severity = nested_document();
    bad_severity["severity"] = json!("fatal");
    assert!(validator.validate(&failure(bad_severity)).is_err());
}

#[test]
fn schemars_definition_refs_itself_and_is_byte_identical_across_runs() {
    let first = serde_json::to_vec(&schemars::schema_for!(Envelope<String>)).unwrap();
    let second = serde_json::to_vec(&schemars::schema_for!(Envelope<String>)).unwrap();
    assert_eq!(first, second);
    let schema: Value = serde_json::from_slice(&first).unwrap();
    let definition = &schema["$defs"]["ScError"];
    assert_eq!(
        definition["properties"]["cause"]["items"]["anyOf"][0]["$ref"],
        "#/$defs/ScError"
    );
    let validator = jsonschema::validator_for(&schema).unwrap();
    validator
        .validate(&failure(nested_document()))
        .expect("real document is valid");
    let mut bad_nested = nested_document();
    bad_nested["cause"][0]
        .as_object_mut()
        .unwrap()
        .remove("code");
    assert!(validator.validate(&failure(bad_nested)).is_err());
}
