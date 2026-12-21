#[expect(dead_code, reason = "main is the example entry point")]
#[path = "../examples/envelope_openapi.rs"]
mod example;

#[test]
fn committed_envelope_document_matches_example() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packages/sc-runtime-ui/schema/envelope.openapi.json"
    );
    let committed = std::fs::read(path).expect("read committed envelope OpenAPI document");
    assert_eq!(
        committed,
        example::document().as_bytes(),
        "packages/sc-runtime-ui/schema/envelope.openapi.json is stale; run `just ui-package-schema`"
    );
}

#[test]
fn example_document_is_deterministic_and_has_exact_components() {
    let document = example::document();
    assert_eq!(document, example::document());
    let document: serde_json::Value = serde_json::from_str(&document).expect("OpenAPI document");
    let keys = document["components"]["schemas"]
        .as_object()
        .expect("schemas")
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            "Envelope",
            "EnvelopeFailure",
            "EnvelopeSuccess",
            "ErrorKind",
            "OpError"
        ]
    );
}

#[test]
fn typed_success_matches_the_committed_envelope_with_typed_data() {
    use utoipa::ToSchema;

    let baseline: serde_json::Value = serde_json::from_str(include_str!(
        "../../../packages/sc-runtime-ui/schema/envelope.openapi.json"
    ))
    .unwrap();
    let mut expected = baseline["components"]["schemas"]["EnvelopeSuccess"].clone();
    expected["properties"]["data"] = serde_json::json!({"type": "string"});

    let mut components = Vec::new();
    sc_command::Envelope::<String>::schemas(&mut components);
    let (_, success) = components
        .into_iter()
        .find(|(name, _)| name == "EnvelopeSuccess_String")
        .expect("typed success schema");
    let mut actual = serde_json::to_value(success).unwrap();
    expected.sort_all_objects();
    actual.sort_all_objects();
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
}
