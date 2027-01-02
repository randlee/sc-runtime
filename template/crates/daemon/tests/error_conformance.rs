//! Every generated error renderer preserves the complete reference failure.
use serde_json::{Value, json};

fn assert_reference(document: &Value) {
    assert_eq!(document["code"], "ERR_CONFORMANCE");
    assert_eq!(document["class"], "PROBE");
    assert_eq!(document["severity"], "error");
    assert_eq!(document["message"], "custom-message-marker");
    assert_eq!(
        document["hints"],
        json!([
            "occurrence-first-marker",
            "occurrence-second-marker",
            "probe-row-hint"
        ])
    );
    assert_eq!(
        document["details"],
        json!({
            "null": null, "text": "text-marker", "int": -7123,
            "uint": u64::MAX, "float": 0.1, "bool": true,
            "list": ["list-marker"], "object": {"key": "object-marker"}, "probe": "typed-marker"
        })
    );
    let causes = document["cause"].as_array().expect("cause array");
    assert_eq!(causes.len(), 2);
    assert_eq!(causes[0]["message"], "outer-cause-marker");
    assert_eq!(causes[1]["details"]["path"], "nested-path-marker");
    assert_eq!(causes[1]["details"]["probe"], "nested-typed-marker");
    assert!(
        causes[1]["hints"]
            .as_array()
            .unwrap()
            .contains(&json!("nested-hint-marker"))
    );
    assert_eq!(causes[1]["cause"][0]["os_error"], 2);
}

#[test]
fn library_cli_and_http_preserve_full_failure() {
    let failure = sc_error::conformance::full_failure();
    let reference: Value = serde_json::from_str(&failure.to_json()).unwrap();
    assert_reference(&reference);
    let library = serde_json::to_value(sc_error_http::ErrorDocument::from(&failure)).unwrap();
    let mut bytes = Vec::new();
    sc_error_cli::write_json(&mut bytes, &failure).unwrap();
    let cli: Value = serde_json::from_slice(&bytes).unwrap();
    let response = sc_error_http::response(&failure, sc_error_http::DEFAULT_STATUS);
    let http: Value = serde_json::from_str(response.body()).unwrap();
    for rendered in [library, cli, http] {
        assert_reference(&rendered);
        assert_eq!(rendered, reference);
    }
}
