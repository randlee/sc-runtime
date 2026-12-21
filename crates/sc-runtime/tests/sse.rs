//! Real-I/O stream handshakes; no sleeps or timing assertions.
#![cfg(feature = "test-util")]

use axum::{
    response::{Sse, sse::Event},
    routing::get,
};
use futures_util::{StreamExt, stream};
use hexide_testing::HANG_GUARD;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use sc_runtime::{Daemon, DaemonConfig, testing::DaemonFixture};
use std::{convert::Infallible, sync::Arc};
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

fn config() -> DaemonConfig {
    serde_json::from_value(serde_json::json!({"endpoint_flag":"tcp:127.0.0.1:0"})).unwrap()
}
fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(HANG_GUARD)
        .build()
        .unwrap()
}
fn base(fixture: &DaemonFixture) -> String {
    let sc_transport::Endpoint::Tcp(addr) = fixture.endpoint() else {
        panic!("TCP");
    };
    format!("http://{addr}")
}
async fn events() -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    Sse::new(stream::once(async { Ok(Event::default().data("ready")) }).chain(stream::pending()))
}

#[tokio::test]
async fn open_project_sse_client_does_not_hold_shutdown() {
    let app = sc_transport::AppName::new("project-sse-test").unwrap();
    let fixture = DaemonFixture::start_with(
        Daemon::builder(&app, &config())
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new().route("/events", get(events))),
        || async {},
    )
    .await
    .unwrap();
    let mut response = client()
        .get(format!("{}/events", base(&fixture)))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let first = response.chunk().await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&first).contains("data: ready"));
    tokio::time::timeout(HANG_GUARD, fixture.shutdown())
        .await
        .expect("shutdown guard")
        .unwrap();
    assert!(
        response.chunk().await.unwrap().is_none(),
        "stream must end even while the client stays open"
    );
}

#[derive(Clone)]
struct Demo;
impl rmcp::ServerHandler for Demo {}

#[tokio::test]
async fn open_mcp_stream_does_not_hold_shutdown() {
    let app = sc_transport::AppName::new("mcp-sse-test").unwrap();
    let fixture = DaemonFixture::start_with(
        Daemon::builder(&app, &config())
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new())
            .mcp(|()| {
                StreamableHttpService::new(
                    || Ok(Demo),
                    Arc::new(LocalSessionManager::default()),
                    StreamableHttpServerConfig::default().with_sse_keep_alive(None),
                )
            }),
        || async {},
    )
    .await
    .unwrap();
    let client = client();
    let initialized = client.post(format!("{}/mcp", base(&fixture)))
        .header("accept", "application/json, text/event-stream")
        .json(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"sse-test","version":"1"}}}))
        .send().await.unwrap();
    assert_eq!(initialized.status(), 200);
    let session = initialized.headers().get("mcp-session-id").unwrap().clone();
    let initial_body = initialized.text().await.unwrap();
    assert!(initial_body.contains("protocolVersion"));
    let initialized = client
        .post(format!("{}/mcp", base(&fixture)))
        .header("mcp-session-id", session.clone())
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-11-25")
        .json(&serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await
        .unwrap();
    assert!(initialized.status().is_success());
    let mut response = client
        .get(format!("{}/mcp", base(&fixture)))
        .header("accept", "text/event-stream")
        .header("mcp-session-id", session)
        .header("mcp-protocol-version", "2025-11-25")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let frame = response.chunk().await.unwrap().unwrap();
    assert!(!frame.is_empty(), "received the initial SSE priming frame");
    tokio::time::timeout(HANG_GUARD, fixture.shutdown())
        .await
        .expect("shutdown guard")
        .unwrap();
    assert!(response.chunk().await.unwrap().is_none());
}

#[tokio::test]
async fn fixture_replaces_a_previously_cancelled_builder_token() {
    let app = sc_transport::AppName::new("fixture-token-test").unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let fixture = DaemonFixture::start_with(
        Daemon::builder(&app, &config())
            .shutdown_on(token)
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new()),
        || async {},
    )
    .await
    .unwrap();
    let body: serde_json::Value = client()
        .get(format!("{}/health", base(&fixture)))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["ok"], true);
    fixture.shutdown().await.unwrap();
}
