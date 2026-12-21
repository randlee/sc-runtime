#![cfg(feature = "test-util")]

mod common;

#[path = "common/child_env.rs"]
mod child_env;

#[cfg(unix)]
use common::HANG_GUARD;
#[cfg(not(unix))]
use hexide_testing::HANG_GUARD;

#[cfg(unix)]
use std::ffi::OsStr;
#[cfg(unix)]
use std::process::{Child, ExitStatus};
use std::sync::Arc;
#[cfg(unix)]
use std::sync::Mutex;

use rmcp::ServerHandler;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
#[cfg(unix)]
use sc_runtime::Daemon;
use sc_runtime::DaemonConfig;
use sc_runtime::testing::DaemonFixture;
use serde::Deserialize;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

#[derive(Clone)]
struct Demo;

impl ServerHandler for Demo {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(rmcp::model::ServerCapabilities::builder().build())
    }
}

fn service(_stores: ()) -> StreamableHttpService<Demo, LocalSessionManager> {
    StreamableHttpService::new(
        || Ok(Demo),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    )
}

#[utoipa::path(get, path = "/project", responses((status = 200, description = "project route")))]
async fn project() -> axum::Json<&'static str> {
    axum::Json("project")
}

fn project_router(_stores: ()) -> OpenApiRouter {
    OpenApiRouter::new().routes(routes!(project))
}

#[derive(Debug, Deserialize)]
struct Envelope {
    version: String,
    ok: bool,
    data: HealthData,
}

#[derive(Debug, Deserialize)]
struct HealthData {
    status: String,
}

#[tokio::test]
async fn one_listener_serves_project_openapi_health_and_mcp() {
    let logger = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
        sc_observability_types::ServiceName::new("fixture-combined").expect("service"),
    ));
    let cleanups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = cleanups.clone();
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .logger(logger.clone())
            .stores(|| async { Ok(()) })
            .routes(project_router)
            .mcp(service),
        move || async move {
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        },
    )
    .await
    .expect("start");

    let body: String = fixture.client().get("/project").await.expect("project");
    assert_eq!(body, "project");

    let spec: serde_json::Value = fixture
        .client()
        .get("/openapi.json")
        .await
        .expect("openapi");
    assert!(spec.get("openapi").is_some(), "{spec}");
    let paths = spec
        .get("paths")
        .and_then(|value| value.as_object())
        .expect("paths");
    assert!(paths.contains_key("/project"), "{paths:?}");

    let health: Envelope = fixture.client().get("/health").await.expect("health");
    assert_eq!(health.version, "1");
    assert!(health.ok);
    assert_eq!(health.data.status, "ok");

    let http = common::http(fixture.endpoint());
    let response = http
        .post(common::url(fixture.endpoint(), "/mcp"))
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "sc-runtime-test", "version": "0.1.0" }
            }
        }))
        .send()
        .await
        .expect("initialize");
    assert!(response.status().is_success(), "{}", response.status());
    let mcp: serde_json::Value = response.json().await.expect("mcp json");
    assert!(mcp.get("result").is_some(), "{mcp}");
    assert!(mcp.get("error").is_none(), "{mcp}");
    assert!(
        !logger.events().is_empty(),
        "injected logger received requests"
    );

    fixture.shutdown().await.expect("shutdown");
    assert_eq!(cleanups.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn missing_mcp_is_not_mounted() {
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("start");
    let response = common::http(fixture.endpoint())
        .get(common::url(fixture.endpoint(), "/mcp"))
        .send()
        .await
        .expect("mcp");
    assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
    let health: Envelope = fixture.client().get("/health").await.expect("health");
    assert!(health.ok);
    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn two_fixtures_are_independent() {
    let first = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("first");
    let second = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("second");
    assert_ne!(first.instance_root(), second.instance_root());
    assert_ne!(first.endpoint_str(), second.endpoint_str());
    let _: String = first.client().get("/project").await.expect("first project");
    let _: String = second
        .client()
        .get("/project")
        .await
        .expect("second project");
    first.shutdown().await.expect("stop first");
    let _: String = second
        .client()
        .get("/project")
        .await
        .expect("second still up");
    second.shutdown().await.expect("stop second");
}

#[tokio::test]
async fn shutdown_closes_the_listener() {
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("start");
    let endpoint = fixture.endpoint().clone();
    let root = fixture.instance_root().to_path_buf();
    fixture.shutdown().await.expect("shutdown");
    let err = sc_transport::Client::new(endpoint.clone())
        .expect("client")
        .get::<String>("/project")
        .await
        .expect_err("down");
    assert!(matches!(
        err,
        sc_transport::TransportError::DaemonNotRunning { .. }
    ));
    if let sc_transport::Endpoint::Uds(path) = endpoint {
        assert!(!path.exists(), "{}", path.display());
    }
    let _ = root;
}

#[cfg(unix)]
#[tokio::test]
async fn second_root_cannot_replace_a_live_socket() {
    let sock_dir = tempfile::tempdir().expect("socket dir");
    let sock = sock_dir.path().join("live.sock");
    let mut config = common::config();
    config.endpoint_flag = Some(format!("uds:{}", sock.display()));
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(config))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("first");
    let other = tempfile::tempdir().expect("other root");
    let mut second = DaemonConfig::default();
    second.transport.instance_root = Some(other.path().to_path_buf());
    second.endpoint_flag = Some(format!("uds:{}", sock.display()));
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let err = Daemon::builder(&common::app(), &second)
        .stores(move || {
            let flag = Arc::clone(&flag);
            async move {
                *flag.lock().expect("flag") = true;
                Ok(())
            }
        })
        .routes(project_router)
        .run()
        .await
        .expect_err("second");
    assert!(err.kind() == sc_runtime::RuntimeErrorKind::BindFailed);
    assert!(sock.exists(), "failed startup removed the live socket");
    let body: String = fixture.client().get("/project").await.expect("still up");
    assert_eq!(body, "project");
    let _ = called;
    fixture.shutdown().await.expect("shutdown");
}

#[cfg(unix)]
#[tokio::test]
async fn explicit_root_defaults_to_daemon_sock() {
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("start");
    let lock = fixture.instance_root().join("daemon.lock");
    let sock = fixture.instance_root().join("daemon.sock");
    assert!(lock.is_file(), "{}", lock.display());
    assert!(sock.exists(), "{}", sock.display());
    let body: String = fixture.client().get("/project").await.expect("project");
    assert_eq!(body, "project");
    let mut second = DaemonConfig::default();
    second.transport.instance_root = Some(fixture.instance_root().to_path_buf());
    let err = Daemon::builder(&common::app(), &second)
        .stores(|| async { Ok(()) })
        .routes(project_router)
        .run()
        .await
        .expect_err("lock");
    assert!(err.kind() == sc_runtime::RuntimeErrorKind::LockHeld);
    fixture.shutdown().await.expect("shutdown");
}

#[cfg(unix)]
#[tokio::test]
async fn endpoint_override_skips_the_default_socket() {
    let sock_dir = tempfile::tempdir().expect("socket dir");
    let sock = sock_dir.path().join("override.sock");
    let mut config = DaemonConfig::default();
    config.endpoint_flag = Some(format!("uds:{}", sock.display()));
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(config))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("start");
    let default_sock = fixture.instance_root().join("daemon.sock");
    assert!(
        !default_sock.exists(),
        "default socket appeared at {}",
        default_sock.display()
    );
    let mut transport = sc_transport::TransportConfig::default();
    transport.instance_root = Some(fixture.instance_root().to_path_buf());
    let flag = format!("uds:{}", sock.display());
    let endpoint =
        sc_transport::resolve_endpoint(&common::app(), Some(OsStr::new(&flag)), None, &transport)
            .expect("resolve");
    let client = sc_transport::Client::new(endpoint).expect("client");
    let body: String = client.get("/project").await.expect("project");
    assert_eq!(body, "project");
    fixture.shutdown().await.expect("shutdown");
}

#[cfg(unix)]
#[tokio::test]
async fn serving_announcement_reports_one_successful_health_check() {
    let root = tempfile::tempdir().expect("sync root");
    let mut sync = common::ChildSync::bind(root.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let endpoint = format!("tcp:{}", listener.local_addr().expect("address"));
    let router = axum::Router::new().route("/health", axum::routing::get(|| async { "ok" }));
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let path = sync.path().to_path_buf();
    let announcement =
        tokio::spawn(async move { common::announce_serving(&endpoint, &path).await });
    sync.expect_line("ready", common::HANG_GUARD)
        .await
        .expect("ready receipt");
    tokio::time::timeout(common::HANG_GUARD, announcement)
        .await
        .expect("announcement guard")
        .expect("announcement");
    server.abort();
    let _ = server.await;
}

#[cfg(unix)]
const EPHEMERAL: &str = "SC_RUNTIME_EPHEMERAL_CI";
#[cfg(unix)]
const SC8_CHILD: &str = "SC_RUNTIME_SC8_CHILD";

/// Non-async child entry. Re-exec must not nest a Tokio runtime inside `#[tokio::test]`.
#[cfg(unix)]
#[test]
fn child_honours_sc_endpoint() {
    if std::env::var_os(SC8_CHILD).is_none() {
        return;
    }
    #[cfg(not(unix))]
    {
        panic!("SC_ENDPOINT child handshake is unix-only");
    }
    #[cfg(unix)]
    {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("child runtime");
        let child = async {
            let root = std::path::PathBuf::from(std::env::var("SC_RUNTIME_SC8_DIR").expect("dir"));
            let endpoint = std::env::var("SC_ENDPOINT").expect("endpoint");
            let sync_sock =
                std::path::PathBuf::from(std::env::var(common::SYNC_SOCK_ENV).expect("sync sock"));
            let (bound_tx, bound_rx) = tokio::sync::oneshot::channel();
            let serve = tokio::spawn(async move {
                let mut config = DaemonConfig::default();
                config.transport.instance_root = Some(root);
                sc_runtime::Daemon::builder(&common::app(), &config)
                    .stores(|| async { Ok(()) })
                    .routes(project_router)
                    .run_with_cleanup_and_bound(
                        move |_| {
                            let _ = bound_tx.send(());
                        },
                        || async {},
                    )
                    .await
            });
            tokio::time::timeout(common::HANG_GUARD, bound_rx)
                .await
                .expect("listener bound guard")
                .expect("listener bound");
            common::announce_serving(&endpoint, &sync_sock).await;
            matches!(serve.await, Ok(Ok(())))
        };
        let ok = runtime.block_on(child); // allow: child process entry
        std::process::exit(if ok { 0 } else { 1 });
    }
}

#[cfg(unix)]
struct ChildGuard {
    child: Option<Child>,
}

#[cfg(unix)]
impl ChildGuard {
    fn spawn(dir: &std::path::Path, endpoint: &str, sync_sock: &std::path::Path) -> Self {
        let mut command = child_env::command(std::env::current_exe().expect("exe"));
        command
            .arg("child_honours_sc_endpoint")
            .arg("--exact")
            .arg("--nocapture")
            .env(EPHEMERAL, "1")
            .env(SC8_CHILD, "1")
            .env("SC_RUNTIME_SC8_DIR", dir)
            .env("SC_ENDPOINT", endpoint)
            .env(common::SYNC_SOCK_ENV, sync_sock);
        Self {
            child: Some(command.spawn().expect("spawn")),
        }
    }

    fn try_wait(&mut self) -> Option<ExitStatus> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                self.child.take();
                Some(status)
            }
            Ok(None) => None,
            Err(err) => panic!("wait for child: {err}"),
        }
    }

    fn kill_and_reap(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(unix)]
impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_and_reap();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn child_daemon_uses_sc_endpoint() {
    if std::env::var_os(EPHEMERAL).is_none() {
        eprintln!("{EPHEMERAL} is unset; REQ-RT-0008 SC4 not run");
        return;
    }
    let root = tempfile::tempdir().expect("root");
    let sock_dir = tempfile::tempdir().expect("socket dir");
    let sock = sock_dir.path().join("override.sock");
    let endpoint = format!("uds:{}", sock.display());
    let mut sync = common::ChildSync::bind(root.path());
    let mut child = ChildGuard::spawn(root.path(), &endpoint, sync.path());
    let mut transport = sc_transport::TransportConfig::default();
    transport.instance_root = Some(root.path().to_path_buf());
    let resolved = sc_transport::resolve_endpoint(
        &common::app(),
        None,
        Some(OsStr::new(&endpoint)),
        &transport,
    )
    .expect("resolve");
    let client = sc_transport::Client::new(resolved).expect("client");
    if let Err(err) = sync.expect_line("ready", common::CHILD_SYNC_BUDGET).await {
        if let Some(status) = child.try_wait() {
            panic!("daemon exited before it became reachable at {endpoint}: {status} ({err})");
        }
        child.kill_and_reap();
        panic!("child daemon did not answer /project ({err})");
    }
    let body = client
        .get::<String>("/project")
        .await
        .unwrap_or_else(|err| {
            child.kill_and_reap();
            panic!("child daemon did not answer /project: {err}");
        });
    assert_eq!(body, "project");
    assert!(
        root.path().join("daemon.lock").is_file(),
        "daemon.lock missing under {}",
        root.path().display()
    );
    child.kill_and_reap();
}

#[tokio::test]
async fn child_uses_the_endpoint_string() {
    if std::env::var_os("SC_RUNTIME_ENDPOINT_CHILD").is_some() {
        assert!(std::env::var_os("SC_RUNTIME_UNDECLARED_ENV_CANARY").is_none());
        let app = common::app();
        let config = DaemonConfig::default();
        let endpoint = sc_transport::resolve_endpoint_from_env(&app, None, &config.transport)
            .expect("resolve");
        let client = sc_transport::Client::new(endpoint).expect("client");
        let body: String = client.get("/project").await.expect("project");
        assert_eq!(body, "project");
        return;
    }
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(common::config()))
            .stores(|| async { Ok(()) })
            .routes(project_router),
        || async {},
    )
    .await
    .expect("start");
    let output_dir = tempfile::tempdir().expect("child output directory");
    let stdout_path = output_dir.path().join("stdout");
    let stderr_path = output_dir.path().join("stderr");
    let mut command = child_env::command(std::env::current_exe().expect("exe"));
    command.env("SC_RUNTIME_UNDECLARED_ENV_CANARY", "1");
    let mut command = child_env::configure(command);
    command
        .arg("child_uses_the_endpoint_string")
        .arg("--exact")
        .env("SC_RUNTIME_ENDPOINT_CHILD", "1")
        .env("SC_ENDPOINT", fixture.endpoint_str())
        .stdout(std::fs::File::create(&stdout_path).expect("child stdout"))
        .stderr(std::fs::File::create(&stderr_path).expect("child stderr"));
    let mut child = tokio::process::Command::from(command)
        .spawn()
        .expect("child");
    let status = match tokio::time::timeout(HANG_GUARD, child.wait()).await {
        Ok(status) => status.expect("child wait"),
        Err(_) => {
            child.kill().await.expect("kill and reap child");
            panic!("child exceeded hang guard");
        }
    };
    assert!(
        status.success(),
        "child failed; stdout: {}; stderr: {}",
        std::fs::read_to_string(stdout_path).expect("read child stdout"),
        std::fs::read_to_string(stderr_path).expect("read child stderr")
    );
    fixture.shutdown().await.expect("shutdown");
}

#[test]
fn daemon_config_json_round_trip_shape() {
    let config: DaemonConfig =
        serde_json::from_str(r#"{"tcp_port":9,"endpoint_flag":null}"#).expect("json");
    assert_eq!(config.transport.tcp_port, Some(9));
    assert!(config.endpoint_flag.is_none());
}

#[cfg(unix)]
#[tokio::test]
async fn uds_skips_the_host_check() {
    let mut config = DaemonConfig::default();
    config.allowed_hosts = vec!["allowed.example".into()];
    let app = sc_transport::AppName::new("uds-host-test").unwrap();
    let fixture = DaemonFixture::start_with(
        Daemon::builder(&app, &config)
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
        .timeout(HANG_GUARD)
        .build()
        .unwrap()
        .get("http://localhost/health")
        .header("host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    fixture.shutdown().await.unwrap();
}
