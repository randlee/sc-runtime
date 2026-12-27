//! REQ-RUN-0715. Check the three upgrade examples against the actual adapters.
use crate::{Envelope, IntoMcp};
use axum::response::IntoResponse;
use serde_json::{Value, json};

#[tokio::test]
async fn failed_operation_examples_match_the_wire() {
    let examples: Vec<Value> = include_str!("0.9.0.md")
        .split("```json")
        .skip(1)
        .map(|block| serde_json::from_str(block.split_once("```").unwrap().0).unwrap())
        .collect();
    let [cli_old, cli, http_old, http, mcp_old, mcp] = examples.as_slice() else {
        panic!("expected a before and after example for CLI, HTTP and MCP");
    };
    assert_eq!(cli_old, http_old);
    assert_eq!(
        mcp_old,
        &json!({"isError": true, "structuredContent": cli_old})
    );
    assert_eq!(cli_old["error"]["kind"], "invalid_input");
    assert_eq!(cli_old["error"]["code"], cli["error"]["code"]);
    assert_eq!(cli_old["error"]["message"], cli["error"]["message"]);

    let failure = || Err::<(), _>(super::input_invalid("name is required"));
    let envelope = Envelope::from(failure());
    assert_eq!(cli, &serde_json::to_value(&envelope).unwrap());
    let response = envelope.into_response();
    assert_eq!(response.status(), 400);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(http, &serde_json::from_slice::<Value>(&body).unwrap());
    let tool = serde_json::to_value(failure().into_mcp().unwrap()).unwrap();
    assert_eq!(
        mcp,
        &json!({"isError": tool["isError"], "structuredContent": tool["structuredContent"]})
    );
}
