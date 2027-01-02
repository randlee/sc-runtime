#![cfg(feature = "python")]
//! Python's exposed ScError preserves the complete conformance failure.
use pyo3::prelude::*;
use serde_json::{Value, json};

#[test]
fn python_sc_error_preserves_the_complete_failure() {
    let failure = sc_error::conformance::full_failure();
    let reference: Value = serde_json::from_str(&failure.to_json()).unwrap();
    Python::attach(|py| {
        let object = Py::new(py, sc_error_py::ScError::from(&failure)).unwrap();
        let text: String = object
            .call_method0(py, "to_json")
            .unwrap()
            .extract(py)
            .unwrap();
        let rendered: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(rendered, reference);
        assert_eq!(rendered["code"], "ERR_CONFORMANCE");
        assert_eq!(rendered["class"], "PROBE");
        assert_eq!(rendered["message"], "custom-message-marker");
        assert_eq!(
            rendered["hints"],
            json!([
                "occurrence-first-marker",
                "occurrence-second-marker",
                "probe-row-hint"
            ])
        );
        assert_eq!(
            rendered["details"],
            json!({"null": null, "text": "text-marker", "int": -7123, "uint": u64::MAX, "float": 0.1, "bool": true, "list": ["list-marker"], "object": {"key": "object-marker"}, "probe": "typed-marker"})
        );
        let cause = rendered["cause"].as_array().unwrap();
        assert_eq!(cause.len(), 2);
        assert_eq!(cause[0]["message"], "outer-cause-marker");
        assert_eq!(cause[1]["details"]["path"], "nested-path-marker");
        assert_eq!(cause[1]["details"]["probe"], "nested-typed-marker");
        assert!(
            cause[1]["hints"]
                .as_array()
                .unwrap()
                .contains(&json!("nested-hint-marker"))
        );
        assert_eq!(cause[1]["cause"][0]["os_error"], 2);
    });
}
