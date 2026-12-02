use sc_command::{Envelope, ErrorKind, OpError};
use serde_json::{Value, json};

#[test]
fn wire_objects_require_every_key_even_when_values_may_be_null() {
    let envelope = json!({"version":"1", "ok":true, "data":null, "error":null});
    assert!(serde_json::from_value::<Envelope<Value>>(envelope.clone()).is_ok());
    for key in ["version", "ok", "data", "error"] {
        let mut missing = envelope.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(
            serde_json::from_value::<Envelope<Value>>(missing).is_err(),
            "missing {key}"
        );
    }
    assert!(serde_json::from_value::<Envelope<Value>>(json!(["1", true, null, null])).is_err());
    assert!(
        serde_json::from_value::<OpError>(json!(["internal", "TEST.ERROR", "error", null, null]))
            .is_err()
    );
    let error = json!({"kind":"internal", "code":"TEST.ERROR", "message":"error", "details":null, "suggested_action":null});
    assert!(serde_json::from_value::<OpError>(error.clone()).is_ok());
    for key in ["kind", "code", "message", "details", "suggested_action"] {
        let mut missing = error.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(
            serde_json::from_value::<OpError>(missing).is_err(),
            "missing {key}"
        );
    }
}

#[test]
fn non_object_details_keep_the_justification_key() {
    let mut error = OpError::from_code(ErrorKind::Internal, "TEST.ERROR", "failed");
    error.details = Some(json!("input"));
    error.remediation = Some(sc_observability_types::Remediation::not_recoverable(
        "manual repair",
    ));
    assert_eq!(
        serde_json::to_value(error).unwrap()["details"],
        json!({"value":"input", "justification":"manual repair"})
    );
}
