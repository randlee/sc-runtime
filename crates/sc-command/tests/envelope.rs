use sc_command::{ENVELOPE_VERSION, Envelope, ErrorDocument, codes};
use sc_error::Error;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Sample {
    name: String,
}

fn error_document() -> ErrorDocument {
    let error = codes::input_invalid("name is empty").with_hint("provide a name");
    ErrorDocument::from(&error)
}

fn round_trip_value<T>(value: &T) -> T
where
    T: Serialize + DeserializeOwned,
{
    let text = serde_json::to_string(value).expect("serialize");
    serde_json::from_str(&text).expect("deserialize")
}

fn fixture(name: &str) -> Value {
    let text = match name {
        "success.json" => include_str!("fixtures/success.json"),
        "failure.json" => include_str!("fixtures/failure.json"),
        _ => panic!("unknown fixture {name}"),
    };
    serde_json::from_str(text).expect("fixture JSON")
}

#[test]
fn success_and_failure_envelopes_keep_the_four_key_contract() {
    let success = Envelope::success(Sample {
        name: "ready".into(),
    });
    let success_json = serde_json::to_value(&success).expect("serialize success");
    assert_eq!(success_json["version"], ENVELOPE_VERSION);
    assert_eq!(success_json["ok"], true);
    assert_eq!(success_json["data"]["name"], "ready");
    assert!(success_json["error"].is_null());

    let failure = Envelope::<Sample>::failure(error_document());
    let failure_json = serde_json::to_value(&failure).expect("serialize failure");
    assert_eq!(failure_json["version"], ENVELOPE_VERSION);
    assert_eq!(failure_json["ok"], false);
    assert!(failure_json["data"].is_null());
    assert_eq!(failure_json["error"]["schema"], "sc-error/1");
    assert_eq!(failure_json["error"]["code"], "INPUT.INVALID");
    assert_eq!(failure_json["error"]["class"], "INVALID_INPUT");
    assert_eq!(
        failure_json["error"]["hints"],
        json!([
            "provide a name",
            "Correct the input to match the operation's schema."
        ])
    );
    assert_eq!(failure_json.as_object().expect("object").len(), 4);
}

#[test]
fn failure_document_matches_the_shared_error_json() {
    let error = codes::input_invalid("bad input").with_hint("correct the field");
    let expected_json = error.to_json();
    let expected: Value = serde_json::from_str(&expected_json).expect("sc-error JSON");
    let envelope: Envelope<()> = Err(error).into();
    let value = serde_json::to_value(&envelope).expect("failure envelope");
    assert_eq!(value["error"], expected);
    let serialized = serde_json::to_string(&envelope).expect("failure wire JSON");
    assert_eq!(
        serialized,
        format!(
            r#"{{"version":"{ENVELOPE_VERSION}","ok":false,"data":null,"error":{expected_json}}}"#
        ),
        "wire field order matches the shared error JSON"
    );
}

#[test]
fn success_and_failure_round_trip_and_into_result_returns_document() {
    let success = Envelope::success(Some(Sample {
        name: "ready".into(),
    }));
    assert_eq!(round_trip_value(&success), success);

    let result: Result<Sample, Error> = Err(codes::input_invalid("name is empty"));
    let failure: Envelope<Sample> = result.into();
    assert_eq!(round_trip_value(&failure), failure);
    assert_eq!(
        failure.into_result().expect_err("failure"),
        Box::new(ErrorDocument::from(&codes::input_invalid("name is empty")))
    );
}

#[test]
fn fixtures_round_trip_without_losing_nested_data_or_error_details() {
    for name in ["success.json", "failure.json"] {
        let input = fixture(name);
        let envelope: Envelope<Value> = serde_json::from_value(input.clone()).expect("envelope");
        let output = serde_json::to_value(envelope).expect("serialized envelope");
        assert_eq!(output, input, "{name}");
    }
    let failure = fixture("failure.json");
    let envelope: Envelope<Value> = serde_json::from_value(failure.clone()).expect("failure");
    assert_eq!(
        serde_json::to_value(envelope).expect("serialized failure")["error"]["details"],
        failure["error"]["details"]
    );
}

#[test]
fn decoder_preserves_a_nonstandard_contract_version() {
    let mut input = fixture("success.json");
    input["version"] = json!("future-version");
    let envelope: Envelope<Value> = serde_json::from_value(input.clone()).expect("envelope");
    assert_eq!(
        serde_json::to_value(envelope).expect("serialized envelope")["version"],
        input["version"]
    );
}

#[test]
fn decoder_requires_all_envelope_keys_and_rejects_contradictions() {
    let value = json!({"version":"1", "ok":true, "data":null, "error":null});
    assert!(serde_json::from_value::<Envelope<Value>>(value.clone()).is_ok());
    for key in ["version", "ok", "data", "error"] {
        let mut missing = value.clone();
        missing.as_object_mut().expect("object").remove(key);
        let error = serde_json::from_value::<Envelope<Value>>(missing).expect_err("missing key");
        assert!(
            error.to_string().starts_with("ENVELOPE.DISCRIMINANT:"),
            "{error}"
        );
    }
    for malformed in [
        json!({"version":"1", "ok":true, "data":null, "error":null, "extra":0}),
        json!({"version":"1", "ok":true, "data":null, "error":{}}),
        json!({"version":"1", "ok":true, "data":null, "error":{"schema":"sc-error/1","code":"x","class":"x","severity":"error","message":"x","details":{},"hints":[],"cause":[]}}),
        json!({"version":"1", "ok":false, "data":{}, "error":error_document()}),
        json!({"version":"1", "ok":true, "data":null, "error":error_document()}),
    ] {
        let error = serde_json::from_value::<Envelope<Value>>(malformed).expect_err("malformed");
        assert!(
            error.to_string().starts_with("ENVELOPE.DISCRIMINANT:"),
            "{error}"
        );
    }
}

#[test]
fn from_result_builds_a_document_from_the_shared_error() {
    let failure: Envelope<()> = Err(codes::input_invalid("bad input")).into();
    let document = failure.error().expect("document");
    assert_eq!(document.schema, "sc-error/1");
    assert_eq!(document.message, "bad input");
}

// REQ-CMD-0003, REQ-CMD-0007
#[test]
fn conversion_has_no_serde_bound_and_envelope_inherits_payload_traits() {
    struct NotSerialize;
    let _: Envelope<NotSerialize> = Ok(NotSerialize).into();
    fn check<T: Serialize + std::fmt::Debug + Clone + PartialEq>() {}
    check::<Envelope<Sample>>();
}

// NFR-CMD-0010: both builds compare against the same wire representation.
#[test]
fn result_conversion_has_feature_independent_json() {
    let sample = Sample {
        name: "ready".into(),
    };
    let data = serde_json::to_value(&sample).unwrap();
    let success: Envelope<Sample> = Ok::<Sample, Error>(sample).into();
    assert_eq!(
        serde_json::to_value(success).unwrap(),
        json!({
            "version":"1", "ok":true, "data":data, "error":null
        })
    );
    let error = codes::input_invalid("bad input");
    let document: Value = serde_json::from_str(&error.to_json()).unwrap();
    let failure: Envelope<Sample> = Err::<Sample, Error>(error).into();
    assert_eq!(
        serde_json::to_value(failure).unwrap(),
        json!({
            "version":"1", "ok":false, "data":null, "error":document
        })
    );
}

// REQ-CMD-0009
#[test]
fn occurrence_hint_precedes_the_declared_hint() {
    sc_error::error_codes! {
        classes { UNAVAILABLE = "Unavailable", }
        OFFLINE wire "TEST.OFFLINE" => UNAVAILABLE, Error, "offline", "retry";
    }
    let failure: Envelope<()> = Err(offline().with_hint("run my-app daemon start")).into();
    assert_eq!(
        serde_json::to_value(failure).unwrap()["error"]["hints"],
        json!(["run my-app daemon start", "retry"])
    );
}
