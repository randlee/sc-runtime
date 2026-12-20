//! Core Host policy tests, included in the library to use the private router.
use crate::mcp_input::with_mcp;
use crate::router::with_host_check;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::get,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

#[tokio::test]
async fn host_entries_match_authorities_and_ports() {
    let router = with_host_check(
        Router::new().route("/op", get(|| async { "accepted" })),
        ["btit.example.com", "localhost:7600", "[::1]", "[::2]:7600"]
            .into_iter()
            .map(|host| host.parse().unwrap())
            .collect(),
    );
    for (host, accepted) in [
        (Some("evil.example"), false),
        (Some("btit.example.com:1"), true),
        (Some("BTIT.EXAMPLE.COM:7601"), true),
        (Some("localhost:7600"), true),
        (Some("localhost:7601"), false),
        (Some("[::1]:45"), true),
        (Some("[::2]:7600"), true),
        (Some("[::2]:7601"), false),
        (Some("bad/host"), false),
        (None, false),
    ] {
        let mut request = Request::builder().uri("/op");
        if let Some(host) = host {
            request = request.header("host", host);
        }
        let response = router
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            if accepted {
                StatusCode::OK
            } else {
                StatusCode::BAD_REQUEST
            },
            "{host:?}"
        );
        if !accepted {
            let body: serde_json::Value =
                serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                    .unwrap();
            assert_eq!(body["error"]["kind"], "invalid_input");
            assert_eq!(body["error"]["code"], "RUNTIME.HOST_REJECTED");
        }
    }
}

#[tokio::test]
async fn empty_host_list_leaves_project_routes_unchanged() {
    let router = with_host_check(
        Router::new().route("/op", get(|| async { "ok" })),
        Vec::new(),
    );
    let response = router
        .oneshot(
            Request::builder()
                .uri("/op")
                .header("host", "evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[derive(Clone)]
struct Demo;
impl rmcp::ServerHandler for Demo {}

#[tokio::test]
async fn mcp_uses_the_configured_router_host_policy() {
    for configured in [false, true] {
        let service = StreamableHttpService::new(
            || Ok(Demo),
            Arc::new(LocalSessionManager::default()),
            StreamableHttpServerConfig::default()
                .with_legacy_session_mode(false)
                .with_json_response(true),
        );
        let router = with_mcp(Router::new(), service, CancellationToken::new(), configured);
        let public_hosts = configured.then(|| "public.example".parse().unwrap());
        let router = with_host_check(router, public_hosts.into_iter().collect());
        for host in ["public.example", "evil.example"] {
            let response = router.clone().oneshot(Request::builder().method("POST").uri("/mcp")
                .header("host", host).header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"host-test","version":"1"}}}"#)).unwrap()).await.unwrap();
            let expected = if !configured {
                StatusCode::FORBIDDEN
            } else if host == "public.example" {
                StatusCode::OK
            } else {
                StatusCode::BAD_REQUEST
            };
            assert_eq!(
                response.status(),
                expected,
                "configured={configured} host={host}"
            );
            if expected == StatusCode::OK {
                let body: serde_json::Value = serde_json::from_slice(
                    &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
                )
                .unwrap();
                assert_eq!(body["result"]["protocolVersion"], "2025-11-25");
            }
        }
    }
}

#[tokio::test]
async fn host_rejection_keeps_request_tracking() {
    let metrics = crate::router::RequestMetrics::new();
    let router = crate::router::with_request_tracking(
        with_host_check(
            crate::router::with_runtime_routes(
                utoipa_axum::router::OpenApiRouter::new(),
                false,
                &tokio_util::sync::CancellationToken::new(),
            )
            .unwrap(),
            vec!["localhost".parse().unwrap()],
        ),
        metrics,
        Arc::new(sc_command::observability::NoopCanonicalLog::named_or_default("host-test")),
    );
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .header("host", "evil.example")
                .header("x-request-id", "host-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(response.headers()["x-request-id"], "host-1");
    let response = router
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["requests"], 1);
    assert_eq!(body["server_errors"], 0);
}

#[tokio::test]
async fn malformed_host_entry_fails_before_stores() {
    for host in [
        "",
        "bad/host",
        "[::1",
        "localhost:wrong",
        "localhost:65536",
        "user@localhost",
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut config = crate::DaemonConfig {
            allowed_hosts: vec![host.into()],
            ..crate::DaemonConfig::default()
        };
        config.transport.instance_root = Some(root.path().into());
        config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
        let app = sc_transport::AppName::new("bad-host-test").unwrap();
        let error = crate::Daemon::builder(&app, &config)
            .stores(|| async {
                Err::<(), _>(crate::RuntimeError::stores_failed(
                    "TEST.STORES",
                    "unexpected stores",
                    "check validation",
                    None,
                ))
            })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new())
            .run()
            .await
            .unwrap_err();
        assert_eq!(
            error.kind(),
            crate::RuntimeErrorKind::HostEntryInvalid,
            "{host}"
        );
        assert_eq!(error.code(), "RUNTIME.HOST_ENTRY_INVALID");
        assert!(!root.path().join("daemon.lock").exists());
    }
}

#[cfg(all(unix, feature = "test-util"))]
#[tokio::test]
async fn uds_skips_the_host_check() {
    let config = crate::DaemonConfig {
        allowed_hosts: vec!["allowed.example".into()],
        ..crate::DaemonConfig::default()
    };
    let app = sc_transport::AppName::new("uds-host-test").unwrap();
    let fixture = crate::testing::DaemonFixture::start_with(
        crate::Daemon::builder(&app, &config)
            .stores(|| async { Ok(()) })
            .routes(|()| utoipa_axum::router::OpenApiRouter::new()),
        || async {},
    )
    .await
    .unwrap();
    let sc_transport::Endpoint::Uds(path) = fixture.endpoint() else {
        panic!("UDS expected");
    };
    let response = reqwest::Client::builder()
        .unix_socket(path.clone())
        .timeout(crate::constants::HANG_GUARD)
        .build()
        .unwrap()
        .get("http://localhost/health")
        .header("host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    fixture.shutdown().await.unwrap();
}
