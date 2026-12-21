//! The `test-util` consumer-testing items exercised against a small in-test app.
#![cfg(feature = "test-util")]

use axum::Json;
use axum::extract::State;
use sc_command::{Envelope, ErrorKind, OpError};
use sc_runtime::testing::{Case, DaemonStub, Expect, RouterHarness, StubScript, check_op_coverage};
use sc_runtime::{Daemon, DaemonConfig};
use sc_transport::{AppName, Client};
use serde_json::{Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

#[derive(Clone)]
struct Counter(u32);

/// The echoed text and the base.
#[derive(serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
struct Reply {
    /// The text.
    text: String,
    /// The stored base.
    base: u32,
}

/// Text to echo back.
#[derive(serde::Deserialize, utoipa::ToSchema)]
struct Echo {
    /// The text.
    text: String,
}

/// Echoes the text with the stored base.
#[utoipa::path(post, path = "/ops/echo.say", description = "Echoes the text with the stored base.", request_body = Echo, responses((status = 200, body = Envelope<Reply>)))]
async fn echo(State(counter): State<Counter>, Json(body): Json<Echo>) -> Envelope<Reply> {
    if body.text.is_empty() {
        return Envelope::failure(OpError::from_code(
            ErrorKind::InvalidInput,
            "ECHO.EMPTY",
            "text is empty",
        ));
    }
    Envelope::success(Reply {
        text: body.text,
        base: counter.0,
    })
}

/// Echoes nothing; present only so a second route can exist.
#[utoipa::path(post, path = "/ops/extra.op", description = "Does nothing.", request_body = Echo, responses((status = 200, body = Envelope<Reply>)))]
async fn extra(Json(_): Json<Echo>) -> Envelope<Reply> {
    Envelope::success(Reply {
        text: String::new(),
        base: 0,
    })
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
        { op: "echo.say", body: |_| json!({ "text": "hi" }), expect: ok },
        { op: "echo.say", body: |_| json!({ "text": "" }), expect: err("ECHO.EMPTY", InvalidInput) },
    ],
    absent_paths: [{ path: "/ops/never" }],
}

#[tokio::test]
async fn harness_serves_state_and_reserved_routes_without_a_lock() {
    let harness = harness().await;
    let response = harness
        .post_json("/ops/echo.say", &json!({ "text": "x" }))
        .await;
    assert_eq!(response.json()["data"], json!({ "text": "x", "base": 7 }));
    assert_eq!(harness.operations().await, ["echo.say"]);
}

#[tokio::test]
#[should_panic(expected = "operations without a case: [\"extra.op\"]")]
async fn a_route_without_a_case_fails_coverage() {
    let app = AppName::new("harness-app").expect("app");
    let builder = Daemon::builder(&app, &DaemonConfig::default())
        .stores(|| async { Ok(Counter(7)) })
        .routes(|counter: Counter| {
            OpenApiRouter::new()
                .routes(routes!(echo))
                .routes(routes!(extra))
                .with_state(counter)
        });
    let harness = RouterHarness::start(builder).await.expect("assemble");
    let cases = [Case::new(
        "echo.say",
        |_| json!({ "text": "a" }),
        Expect::Ok,
    )];
    check_op_coverage(&harness, &cases).await;
}

async fn replay_script(stub: DaemonStub) {
    let success = Envelope::success(json!({ "id": "a" }));
    let failure: Envelope<Value> =
        Envelope::failure(OpError::from_code(ErrorKind::NotFound, "X.GONE", "gone"));
    let client = Client::new(stub.endpoint().clone()).expect("client");
    let ok: Envelope<Value> = client.post("/ok", &json!({ "n": 1 })).await.expect("ok");
    assert_eq!(ok, success);
    let gone: Envelope<Value> = client.post("/gone", &json!({})).await.expect("gone");
    assert_eq!(gone, failure);
    let decode = client.get::<Value>("/raw").await.expect_err("decode");
    assert_eq!(decode.code(), "TRANSPORT.RESPONSE_DECODE");
    assert!(client.get::<Value>("/other").await.is_err());
    let seen = stub.requests();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0].body, br#"{"n":1}"#);
    assert!(seen[..3].iter().all(|request| request.matched));
    assert!(!seen[3].matched);
}

fn script() -> StubScript {
    let success = Envelope::success(json!({ "id": "a" }));
    let failure: Envelope<Value> =
        Envelope::failure(OpError::from_code(ErrorKind::NotFound, "X.GONE", "gone"));
    StubScript::new()
        .envelope("POST", "/ok", &success)
        .envelope("POST", "/gone", &failure)
        .raw("GET", "/raw", 200, b"not-json")
}

#[cfg(unix)]
#[tokio::test]
async fn stub_replays_the_script_over_uds() {
    replay_script(DaemonStub::start(script()).await.expect("stub")).await;
}

#[tokio::test]
async fn stub_replays_the_script_over_tcp() {
    replay_script(DaemonStub::start_tcp(script()).await.expect("stub")).await;
}

#[tokio::test(start_paused = true)]
async fn never_answer_ends_only_through_the_client_deadline() {
    let stub = DaemonStub::start_tcp(StubScript::new().never("GET", "/health"))
        .await
        .expect("stub");
    let client = Client::new(stub.endpoint().clone()).expect("client");
    let error = hexide_testing::await_guarded(client.get::<Value>("/health"), &"never answer")
        .await
        .expect_err("the stub never answers");
    assert_eq!(error.code(), "TRANSPORT.TIMED_OUT");
}
