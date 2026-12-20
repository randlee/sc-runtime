//! The `testing` feature exercised against a small in-test app.

use axum::Json;
use axum::extract::State;
use sc_command::{Envelope, ErrorKind, OpError};
use sc_runtime::testing::{DaemonStub, Method, RouterHarness, StatusCode, StubScript};
use sc_runtime::{Daemon, DaemonConfig};
use sc_transport::{AppName, Client};
use serde_json::{Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

#[derive(Clone)]
struct Counter(u32);

#[derive(serde::Deserialize, utoipa::ToSchema)]
struct Echo {
    text: String,
}

#[utoipa::path(post, path = "/ops/echo", request_body = Echo, responses((status = 200, body = String)))]
async fn echo(State(counter): State<Counter>, Json(body): Json<Echo>) -> Envelope<Value> {
    if body.text.is_empty() {
        return Envelope::failure(OpError::from_code(
            ErrorKind::InvalidInput,
            "ECHO.EMPTY",
            "text is empty",
        ));
    }
    Envelope::success(json!({ "text": body.text, "base": counter.0 }))
}

async fn harness() -> RouterHarness {
    let app = AppName::new("harness-app").expect("app");
    let builder = Daemon::builder(&app, &DaemonConfig::default())
        .stores(|| async { Ok(Counter(7)) })
        .routes(|counter: Counter| {
            OpenApiRouter::new()
                .routes(routes!(echo))
                .with_state(counter)
        });
    RouterHarness::start(builder).await.expect("assemble")
}

sc_runtime::contract_suite! {
    name: echo_contract,
    harness: harness,
    cases: [
        { path: "/ops/echo", body: |_| json!({ "text": "hi" }), expect: ok },
        { path: "/ops/echo", body: |_| json!({ "text": "" }), expect: err("ECHO.EMPTY", InvalidInput) },
    ],
    absent_paths: [
        { path: "/ops/never" },
    ],
}

#[tokio::test]
async fn harness_serves_state_and_reserved_routes_without_a_lock() {
    let harness = harness().await;
    let response = harness
        .post_json("/ops/echo", &json!({ "text": "x" }))
        .await;
    assert_eq!(response.json()["data"], json!({ "text": "x", "base": 7 }));
    let metrics = harness.get("/metrics").await.json();
    assert_eq!(metrics["requests"], 1);
}

#[cfg(unix)]
#[tokio::test]
async fn stub_replays_the_script_and_records_requests() {
    let success = Envelope::success(json!({ "id": "a" }));
    let failure: Envelope<Value> =
        Envelope::failure(OpError::from_code(ErrorKind::NotFound, "X.GONE", "gone"));
    let script = StubScript::new()
        .envelope(Method::POST, "/ok", &success)
        .envelope(Method::POST, "/gone", &failure)
        .raw(Method::GET, "/raw", StatusCode::OK, b"not-json");
    let stub = DaemonStub::start(script).await.expect("stub");
    let client = Client::new(stub.endpoint().clone()).expect("client");

    let ok: Envelope<Value> = client.post("/ok", &json!({ "n": 1 })).await.expect("ok");
    assert_eq!(ok, success);
    let gone: Envelope<Value> = client.post("/gone", &json!({})).await.expect("gone");
    assert_eq!(gone, failure);
    let decode = client.get::<Value>("/raw").await.expect_err("decode");
    assert_eq!(decode.code(), "TRANSPORT.RESPONSE_DECODE");
    let unscripted = client.get::<Value>("/other").await;
    assert!(unscripted.is_err());

    let seen = stub.requests();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0].body, br#"{"n":1}"#);
    assert!(seen[..3].iter().all(|request| request.matched));
    assert!(!seen[3].matched);
}
