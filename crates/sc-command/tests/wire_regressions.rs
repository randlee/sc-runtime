use sc_command::{Envelope, codes};
use serde_json::Value;

#[test]
fn raw_wire_deserialization_rejects_duplicate_envelope_fields_as_discriminants() {
    let duplicate_ok = r#"{"version":"1","ok":false,"ok":true,"data":null,"error":null}"#;
    let error = serde_json::from_str::<Envelope<Value>>(duplicate_ok).expect_err("duplicate ok");
    assert!(error.to_string().starts_with("ENVELOPE.DISCRIMINANT:"));

    let document = serde_json::to_string(&sc_command::ErrorDocument::from(&codes::input_invalid(
        "bad",
    )))
    .expect("document");
    let duplicate_nested =
        document.replacen("\"schema\":", "\"schema\":\"sc-error/1\",\"schema\":", 1);
    let raw =
        format!("{{\"version\":\"1\",\"ok\":false,\"data\":null,\"error\":{duplicate_nested}}}");
    let error = serde_json::from_str::<Envelope<Value>>(&raw).expect_err("duplicate nested schema");
    assert!(error.to_string().starts_with("ENVELOPE.DISCRIMINANT:"));
}

#[test]
fn generated_codes_expose_the_stable_wire_names() {
    assert_eq!(codes::input_invalid("bad").code().wire(), "INPUT.INVALID");
    assert_eq!(
        codes::ops_duplicate_name("x").code().wire(),
        "OPS.DUPLICATE_NAME"
    );
    assert_eq!(
        codes::ops_schema_component_collision("x").code().wire(),
        "OPS.SCHEMA_COMPONENT_COLLISION"
    );
    assert_eq!(
        codes::envelope_discriminant("bad").code().wire(),
        "ENVELOPE.DISCRIMINANT"
    );
}

// REQ-CMD-0002: structs encoded by position are not envelope objects.
#[test]
fn positional_arrays_are_rejected_at_both_object_boundaries() {
    use serde_json::json;
    let document = sc_command::ErrorDocument::from(&codes::input_invalid("bad"));
    let positional = json!([
        document.schema,
        document.code,
        document.class,
        document.severity,
        document.message,
        document.details,
        document.hints,
        document.cause
    ]);
    for value in [
        json!(["1", true, null, null]),
        json!({"version":"1", "ok":false, "data":null, "error":positional}),
    ] {
        let raw = value.to_string();
        for error in [
            serde_json::from_value::<Envelope<Value>>(value).unwrap_err(),
            serde_json::from_str::<Envelope<Value>>(&raw).unwrap_err(),
        ] {
            assert!(error.to_string().starts_with("ENVELOPE.DISCRIMINANT:"));
        }
    }
}
