//! Server-feature HTTP and MCP conversion tests.

use axum::body::to_bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use rmcp::model::CallToolResult;
use sc_command::{Envelope, ErrorDocument, IntoMcp, codes};
use sc_error::{Error, error_codes};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

mod sample_codes {
    use super::error_codes;
    error_codes! {
        classes {
            INVALID_INPUT = "input",
            NOT_FOUND = "missing",
            CONFLICT = "conflict",
            UNAVAILABLE = "unavailable",
            INTERNAL = "internal",
        }
        BAD_INPUT wire "TEST.BAD_INPUT" => INVALID_INPUT, Error, "bad input", "correct input";
        MISSING wire "TEST.MISSING" => NOT_FOUND, Error, "missing", "create it";
        CLASH wire "TEST.CLASH" => CONFLICT, Error, "conflict", "retry later";
        DOWN wire "TEST.DOWN" => UNAVAILABLE, Error, "unavailable", "retry later";
        BROKEN wire "TEST.BROKEN" => INTERNAL, Error, "broken", "report the issue";
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Sample {
    name: String,
}

fn sample() -> Sample {
    Sample {
        name: "sample".into(),
    }
}

fn errors() -> [(Error, StatusCode); 5] {
    [
        (sample_codes::bad_input(), StatusCode::BAD_REQUEST),
        (sample_codes::missing(), StatusCode::NOT_FOUND),
        (sample_codes::clash(), StatusCode::CONFLICT),
        (sample_codes::down(), StatusCode::SERVICE_UNAVAILABLE),
        (sample_codes::broken(), StatusCode::INTERNAL_SERVER_ERROR),
    ]
}

struct Boom;

impl Serialize for Boom {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Boom", 1)?;
        state.serialize_field("nope", &BoomField)?;
        state.end()
    }
}

struct BoomField;

impl Serialize for BoomField {
    fn serialize<S: Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("payload serialization failed"))
    }
}

async fn response_json(envelope: Envelope<impl Serialize>) -> (StatusCode, Value) {
    let response = envelope.into_response();
    let status = response.status();
    assert_eq!(
        response.headers()[axum::http::header::CONTENT_TYPE],
        "application/json"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, serde_json::from_slice(&bytes).expect("JSON body"))
}

fn envelope_from_tool(result: &CallToolResult) -> Value {
    let structured = result
        .structured_content
        .clone()
        .expect("structured envelope");
    let text = result.content.first().unwrap().as_text().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&text.text).unwrap(),
        structured
    );
    structured
}

#[tokio::test]
async fn success_response_is_200_json() {
    let envelope = Envelope::success(sample());
    let (status, body) = response_json(envelope.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let tool = Ok::<Sample, Error>(sample()).into_mcp().unwrap();
    assert_ne!(tool.is_error, Some(true));
    let structured = envelope_from_tool(&tool);
    assert_eq!(structured["ok"], true);
    assert_eq!(structured["data"], serde_json::to_value(sample()).unwrap());
    assert_eq!(structured, body);
    assert_eq!(body, serde_json::to_value(envelope).expect("envelope JSON"));
}

#[tokio::test]
async fn every_declared_class_maps_to_its_http_status() {
    for (error, expected_status) in errors() {
        let envelope = Envelope::<Sample>::from(Err(error.clone()));
        let (status, body) = response_json(envelope.clone()).await;
        assert_eq!(status, expected_status);
        assert_eq!(body["error"]["schema"], "sc-error/1");
        assert_eq!(body, serde_json::to_value(envelope).expect("envelope JSON"));
    }
}

#[tokio::test]
async fn serialization_failure_returns_500_with_the_declared_error_document() {
    let (status, body) = response_json(Envelope::success(Boom)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["code"], "ENVELOPE.SERIALIZATION");
    assert_eq!(body["error"]["class"], "INTERNAL");
    assert_eq!(body["error"]["schema"], "sc-error/1");
    assert!(
        body["error"]["cause"][0]["message"]
            .as_str()
            .expect("cause")
            .contains("payload serialization failed")
    );
}

#[tokio::test]
async fn tool_result_carries_same_envelope_as_http() {
    let expected = ErrorDocument::from(&sample_codes::missing());
    let result = Err::<Sample, _>(sample_codes::missing())
        .into_mcp()
        .expect("MCP result");
    assert_eq!(result.is_error, Some(true));
    let envelope = envelope_from_tool(&result);
    assert_eq!(envelope["ok"], false);
    assert!(envelope["data"].is_null());
    assert_eq!(
        envelope["error"],
        serde_json::from_str::<Value>(&sample_codes::missing().to_json()).unwrap()
    );
    assert_eq!(
        envelope["error"],
        serde_json::to_value(&expected).expect("document")
    );
    let (status, http) = response_json(Envelope::<Sample>::failure(expected)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(envelope, http);
}

#[tokio::test]
async fn mcp_serialization_failure_has_the_shared_document() {
    let error = Ok::<_, Error>(Boom).into_mcp().expect_err("MCP error");
    let data = error.data.expect("error document");
    let expected = serde_json::to_value(ErrorDocument::from(
        &codes::envelope_serialization()
            .with_source(std::io::Error::other("payload serialization failed")),
    ))
    .expect("document");
    assert_eq!(data, expected);
    let (_, http) = response_json(Envelope::success(Boom)).await;
    assert_eq!(data, http["error"]);
}
