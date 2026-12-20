#![cfg(test)]

//! Core static UI and input-envelope tests; no listener unless explicitly marked.
use crate::router::{invalid_input_envelopes, with_runtime_routes, with_ui};
use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::{get, post},
};
use tower::ServiceExt;
use utoipa_axum::router::OpenApiRouter;

fn files() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("index.html"), "<h1>app</h1>").unwrap();
    std::fs::write(dir.path().join("assets/app.js"), "export const app = 1;").unwrap();
    dir
}

async fn response(router: Router, method: &str, uri: &str) -> axum::response::Response {
    router
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn ui_files_spa_methods_and_routes() {
    let dir = files();
    let project = OpenApiRouter::new().route("/ops/real", post(|| async { "project" }));
    let router = with_runtime_routes(project, true, &tokio_util::sync::CancellationToken::new())
        .unwrap()
        .route("/mcp", get(|| async { "mcp" }));
    let router = crate::router::with_request_tracking(
        with_ui(router, dir.path()),
        crate::router::RequestMetrics::default(),
        std::sync::Arc::new(
            sc_command::observability::NoopCanonicalLog::named_or_default("ui-test"),
        ),
    );
    for (method, uri, status, body) in [
        ("GET", "/assets/app.js", 200, Some("export const app = 1;")),
        ("GET", "/widgets/42", 200, Some("<h1>app</h1>")),
        ("GET", "/assets/missing.js", 200, Some("<h1>app</h1>")),
        ("HEAD", "/widgets/42", 200, Some("")),
        ("POST", "/ops/unknown", 405, Some("")),
        ("POST", "/ops/real", 200, Some("project")),
        ("GET", "/health", 200, None),
        ("GET", "/openapi.json", 200, None),
        ("GET", "/metrics", 200, None),
        ("GET", "/mcp", 200, Some("mcp")),
    ] {
        let result = response(router.clone(), method, uri).await;
        assert_eq!(result.status().as_u16(), status, "{method} {uri}");
        assert!(result.headers().get("cache-control").is_none());
        let bytes = to_bytes(result.into_body(), usize::MAX).await.unwrap();
        if let Some(body) = body {
            assert_eq!(bytes, body, "{method} {uri}");
        } else {
            assert!(
                serde_json::from_slice::<serde_json::Value>(&bytes).is_ok(),
                "{uri}"
            );
        }
    }
}

#[tokio::test]
async fn unset_ui_and_missing_directory() {
    let router = with_runtime_routes(
        OpenApiRouter::new(),
        false,
        &tokio_util::sync::CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(
        response(router.clone(), "GET", "/missing").await.status(),
        StatusCode::NOT_FOUND
    );
    let dir = tempfile::tempdir().unwrap();
    let router = with_ui(router, &dir.path().join("not-created"));
    assert_eq!(
        response(router, "GET", "/missing").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn ui_replaces_the_project_fallback_on_axum_08() {
    let dir = files();
    let project =
        OpenApiRouter::new().fallback(|| async { (StatusCode::IM_A_TEAPOT, "project fallback") });
    let router =
        with_runtime_routes(project, false, &tokio_util::sync::CancellationToken::new()).unwrap();
    assert_eq!(
        response(router.clone(), "GET", "/page").await.status(),
        StatusCode::IM_A_TEAPOT
    );
    let response = response(with_ui(router, dir.path()), "GET", "/page").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(response.into_body(), usize::MAX).await.unwrap(),
        "<h1>app</h1>"
    );
}

#[derive(serde::Deserialize)]
struct Input {
    name: String,
}

#[tokio::test]
async fn malformed_json_is_input_invalid_envelope() {
    let router = Router::new()
        .route(
            "/op",
            post(|Json(input): Json<Input>| async move { input.name }),
        )
        .route_layer(axum::middleware::from_fn(invalid_input_envelopes));
    for (body, content_type) in [
        (r#"{"name":42}"#, "application/json"),
        ("not JSON", "text/plain"),
        ("{", "application/json"),
    ] {
        let result = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/op")
                    .header("content-type", content_type)
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::BAD_REQUEST);
        let value: serde_json::Value =
            serde_json::from_slice(&to_bytes(result.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(value["error"]["code"], "INPUT.INVALID");
        assert_eq!(value["error"]["kind"], "invalid_input");
        assert!(!value["error"]["message"].as_str().unwrap().is_empty());
    }
    assert_eq!(
        response(router.clone(), "GET", "/unknown").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn wrong_project_method_is_input_invalid() {
    let project = OpenApiRouter::new().route("/op", post(|| async { "project" }));
    let router =
        with_runtime_routes(project, false, &tokio_util::sync::CancellationToken::new()).unwrap();
    assert_input_invalid(response(router, "GET", "/op").await, "Method Not Allowed").await;
}

#[tokio::test]
async fn empty_project_rejection_uses_canonical_reason() {
    let project = OpenApiRouter::new()
        .route("/empty", get(|| async { StatusCode::BAD_REQUEST }))
        .route(
            "/empty-text",
            get(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    [("content-type", "text/plain")],
                    Body::empty(),
                )
            }),
        );
    let router =
        with_runtime_routes(project, false, &tokio_util::sync::CancellationToken::new()).unwrap();
    for path in ["/empty", "/empty-text"] {
        assert_input_invalid(response(router.clone(), "GET", path).await, "Bad Request").await;
    }
}

async fn assert_input_invalid(result: axum::response::Response, message: &str) {
    assert_eq!(result.headers()["content-type"], "application/json");
    assert_eq!(result.status(), StatusCode::BAD_REQUEST);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(result.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(value["error"]["code"], "INPUT.INVALID");
    assert_eq!(value["error"]["kind"], "invalid_input");
    assert_eq!(value["error"]["message"], message);
}

#[tokio::test]
async fn route_own_json_4xx_and_mcp_failures_pass_through() {
    let router = Router::new()
        .route(
            "/json",
            get(|| async {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({"own":"error"})),
                )
            }),
        )
        .route_layer(axum::middleware::from_fn(invalid_input_envelopes))
        .route(
            "/mcp",
            get(|| async { (StatusCode::BAD_REQUEST, "mcp plain") }),
        );
    for (uri, status, expected) in [
        ("/json", 422, r#"{"own":"error"}"#),
        ("/mcp", 400, "mcp plain"),
    ] {
        let result = response(router.clone(), "GET", uri).await;
        assert_eq!(result.status().as_u16(), status);
        assert_eq!(
            to_bytes(result.into_body(), usize::MAX).await.unwrap(),
            expected
        );
    }
}

#[tokio::test]
async fn non_json_project_errors_use_response_text() {
    let router = OpenApiRouter::new()
        .route(
            "/missing",
            get(|| async { (StatusCode::NOT_FOUND, "plain missing") }),
        )
        .route(
            "/html",
            get(|| async { (StatusCode::BAD_REQUEST, axum::response::Html("<p>bad</p>")) }),
        );
    let router =
        with_runtime_routes(router, false, &tokio_util::sync::CancellationToken::new()).unwrap();
    assert_input_invalid(
        response(router.clone(), "GET", "/missing").await,
        "plain missing",
    )
    .await;
    assert_input_invalid(response(router, "GET", "/html").await, "<p>bad</p>").await;
}

#[tokio::test]
async fn relative_ui_fails_before_lock_stores_and_bind() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = crate::DaemonConfig::default();
    config.transport.instance_root = Some(dir.path().into());
    config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    config.ui_dir = Some("relative".into());
    let app = sc_transport::AppName::new("relative-ui-test").unwrap();
    let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observer = opened.clone();
    let bound = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let bound_observer = bound.clone();
    let error = crate::Daemon::builder(&app, &config)
        .stores(move || async move {
            observer.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        })
        .routes(|()| OpenApiRouter::new())
        .run_with_cleanup_and_bound(
            move |_| {
                bound_observer.store(true, std::sync::atomic::Ordering::SeqCst);
            },
            || async {},
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), crate::RuntimeErrorKind::UiDirRelative);
    assert_eq!(error.code(), "RUNTIME.UI_DIR_RELATIVE");
    assert!(!opened.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!bound.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!dir.path().join("daemon.lock").exists());
}

#[cfg(feature = "test-util")]
#[tokio::test]
async fn tcp_fixture_serves_ui_and_host_checked_project_route() {
    let dir = files();
    let config = crate::DaemonConfig {
        endpoint_flag: Some("tcp:127.0.0.1:0".into()),
        allowed_hosts: vec!["127.0.0.1".into(), "public.example".into()],
        ui_dir: Some(dir.path().into()),
        ..crate::DaemonConfig::default()
    };
    let app = sc_transport::AppName::new("ui-adapter-test").unwrap();
    let fixture = crate::testing::DaemonFixture::start_with(
        crate::Daemon::builder(&app, &config)
            .stores(|| async { Ok(()) })
            .routes(|()| {
                OpenApiRouter::new().route(
                    "/op",
                    post(|| async { sc_command::Envelope::success("project") }),
                )
            }),
        || async {},
    )
    .await
    .unwrap();
    let sc_transport::Endpoint::Tcp(addr) = fixture.endpoint() else {
        panic!("TCP");
    };
    let client = reqwest::Client::builder()
        .timeout(crate::constants::HANG_GUARD)
        .build()
        .unwrap();
    let page = client
        .get(format!("http://{addr}/page"))
        .header("host", "public.example")
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.text().await.unwrap(), "<h1>app</h1>");
    let project: serde_json::Value = client
        .post(format!("http://{addr}/op"))
        .header("host", "public.example")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(project["data"], "project");
    let denied = client
        .get(format!("http://{addr}/page"))
        .header("host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::BAD_REQUEST);
    fixture.shutdown().await.unwrap();
}

#[tokio::test]
async fn oversized_json_is_input_invalid_envelope() {
    let router = Router::new()
        .route(
            "/limited",
            post(|Json(input): Json<Input>| async move { input.name }),
        )
        .layer(axum::extract::DefaultBodyLimit::max(8))
        .route_layer(axum::middleware::from_fn(invalid_input_envelopes));
    let result = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/limited")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"long name"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(result.status(), StatusCode::BAD_REQUEST);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(result.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(value["error"]["code"], "INPUT.INVALID");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("length limit")
    );
}

#[tokio::test]
async fn oversized_plain_text_rejection_preserves_the_body_error() {
    let router = Router::new()
        .route(
            "/oversized",
            get(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    "x".repeat(crate::constants::INVALID_INPUT_BODY_LIMIT + 1),
                )
            }),
        )
        .route_layer(axum::middleware::from_fn(invalid_input_envelopes));
    let result = response(router, "GET", "/oversized").await;
    assert_eq!(result.status(), StatusCode::BAD_REQUEST);
    assert!(
        result.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    let error = to_bytes(result.into_body(), usize::MAX)
        .await
        .expect_err("over-limit response keeps a body error rather than silently succeeding");
    assert!(error.to_string().contains("length limit"), "{error}");
}
