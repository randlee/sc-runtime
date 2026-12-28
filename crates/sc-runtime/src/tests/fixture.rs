#![cfg(test)]
//! Crate tests that need the private shutdown trigger or a known instance root.

use std::error::Error as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rmcp::ServerHandler;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::sync::oneshot;
use utoipa_axum::router::OpenApiRouter;

use crate::shutdown::RunControl;
use crate::{Daemon, DaemonConfig, RuntimeError};

fn app() -> sc_transport::AppName {
    match sc_transport::AppName::new("sc-runtime-test") {
        Ok(app) => app,
        Err(_) => panic!("sc-runtime-test is a valid application name"),
    }
}

fn rooted_config(root: &std::path::Path) -> DaemonConfig {
    let mut config = DaemonConfig::default();
    config.transport.instance_root = Some(root.to_path_buf());
    #[cfg(unix)]
    {
        config.endpoint_flag = Some(format!("uds:{}", root.join("daemon.sock").display()));
    }
    #[cfg(windows)]
    {
        let addr = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0));
        config.endpoint_flag = Some(format!("tcp:{addr}"));
    }
    config
}

#[derive(Clone)]
struct Demo;

impl ServerHandler for Demo {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(rmcp::model::ServerCapabilities::builder().build())
    }
}

fn demo_service(_stores: ()) -> StreamableHttpService<Demo, LocalSessionManager> {
    StreamableHttpService::new(
        || Ok(Demo),
        std::sync::Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    )
}

#[tokio::test]
async fn lock_precedes_stores_then_routes_and_mcp() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = rooted_config(dir.path());
    let order = Arc::new(Mutex::new(Vec::new()));
    let lock_path = dir.path().join("daemon.lock");
    let (ready_tx, ready_rx) = oneshot::channel();
    let stop_tx = tokio_util::sync::CancellationToken::new();
    let stop_rx = stop_tx.clone();
    let recorded = Arc::clone(&order);
    let order_for_task = Arc::clone(&order);
    let task = tokio::spawn(async move {
        Daemon::builder(&app(), &config)
            .stores(move || {
                let recorded = Arc::clone(&recorded);
                let lock_path = lock_path.clone();
                async move {
                    let file = std::fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(&lock_path)
                        .expect("lock file");
                    assert!(file.try_lock().is_err(), "daemon.lock must already be held");
                    recorded.lock().expect("order").push("stores");
                    Ok(())
                }
            })
            .routes({
                let recorded = Arc::clone(&order_for_task);
                move |()| {
                    recorded.lock().expect("order").push("routes");
                    OpenApiRouter::new()
                }
            })
            .mcp({
                let recorded = Arc::clone(&order_for_task);
                move |stores| {
                    recorded.lock().expect("order").push("mcp");
                    demo_service(stores)
                }
            })
            .shutdown_on(stop_rx)
            .with_control(RunControl::detached())
            .run_with_cleanup_and_bound(
                move |ep| {
                    let _ = ready_tx.send(ep);
                },
                || async {},
            )
            .await
    });
    let _endpoint = hexide_testing::await_guarded(ready_rx, &order)
        .await
        .expect("daemon ready");
    let seen = order.lock().expect("order").clone();
    assert_eq!(seen.first().copied(), Some("stores"));
    assert_eq!(seen.len(), 3);
    assert!(seen.contains(&"routes"));
    assert!(seen.contains(&"mcp"));
    stop_tx.cancel();
    hexide_testing::await_guarded(task, &seen)
        .await
        .expect("join")
        .expect("run");
}

#[tokio::test]
async fn lock_contention_skips_stores() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = rooted_config(dir.path());
    let (ready_tx, ready_rx) = oneshot::channel();
    let stop_tx = tokio_util::sync::CancellationToken::new();
    let stop_rx = stop_tx.clone();
    let held = tokio::spawn({
        let config = config.clone();
        async move {
            Daemon::builder(&app(), &config)
                .stores(|| async { Ok(()) })
                .routes(|()| OpenApiRouter::new())
                .shutdown_on(stop_rx)
                .with_control(RunControl::detached())
                .run_with_cleanup_and_bound(
                    move |ep| {
                        let _ = ready_tx.send(ep);
                    },
                    || async {},
                )
                .await
        }
    });
    hexide_testing::await_guarded(ready_rx, &"holder readiness hang guard")
        .await
        .expect("holder ready");
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let err = Daemon::builder(&app(), &config)
        .stores(move || {
            let flag = Arc::clone(&flag);
            async move {
                *flag.lock().expect("flag") = true;
                Ok(())
            }
        })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
        .expect_err("second daemon");
    assert!(matches!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::LockHeld { .. })
    ));
    assert_eq!(err.code().wire(), "RUNTIME.LOCK_HELD");
    assert!(!*called.lock().expect("flag"));
    stop_tx.cancel();
    hexide_testing::await_guarded(held, &"holder shutdown hang guard")
        .await
        .expect("join")
        .expect("holder");
    assert!(
        dir.path().join("daemon.lock").is_file(),
        "shutdown must not delete daemon.lock"
    );
}

#[tokio::test]
async fn stores_error_skips_routes_and_bind() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    let endpoint = dir.path().join("daemon.sock");
    config.endpoint_flag = Some(format!("uds:{}", endpoint.display()));
    let routes_called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&routes_called);
    let err = Daemon::builder(&app(), &config)
        .stores(|| async {
            Err(crate::tests::store_errors::make(
                crate::tests::store_errors::OPEN,
                "the store did not open",
                "check the database path",
                Some("disk full".to_owned()),
            ))
        })
        .routes(move |()| {
            *flag.lock().expect("flag") = true;
            OpenApiRouter::new()
        })
        .run()
        .await
        .expect_err("stores");
    assert!(matches!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::StoresFailed { .. })
    ));
    assert_eq!(err.code(), crate::codes::STORES_FAILED);
    let original = err
        .source()
        .unwrap()
        .downcast_ref::<sc_error::Error>()
        .unwrap();
    let _code = original.code().wire();
    let _message = original.message();
    let _remediation = original.fields().hints.join(" ");
    let _cause = original.source().map(ToString::to_string);
    assert_eq!(_code, "STORE.OPEN");
    assert_eq!(_message, "the store did not open");
    assert_eq!(_remediation, "check the database path");
    assert_eq!(_cause.as_deref(), Some("disk full"));
    assert!(!*routes_called.lock().expect("flag"));
    assert!(!endpoint.exists());
}

#[tokio::test]
async fn file_instance_root_is_not_lock_held() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("not-a-directory");
    std::fs::write(&file, b"x").expect("file");
    let config = rooted_config(&file);
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let err = Daemon::builder(&app(), &config)
        .stores(move || {
            let flag = Arc::clone(&flag);
            async move {
                *flag.lock().expect("flag") = true;
                Ok(())
            }
        })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
        .expect_err("file root");
    assert!(matches!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::InstanceFailed { .. })
    ));
    assert_ne!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::LockHeld {})
    );
    let source = std::error::Error::source(&err).expect("instance I/O source");
    let io = source.downcast_ref::<std::io::Error>().expect("OS error");
    assert!(io.raw_os_error().is_some());
    let document: serde_json::Value = serde_json::from_str(&err.to_json()).expect("error document");
    assert_eq!(document["details"]["operation"], "create instance root");
    assert_eq!(document["details"]["path"], file.display().to_string());
    assert_eq!(document["cause"][0]["message"], io.to_string());
    assert_eq!(document["cause"][0]["os_error"], io.raw_os_error().unwrap());
    assert!(!*called.lock().expect("flag"));
}

#[tokio::test]
async fn bad_endpoint_does_not_bind() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some("not-an-endpoint".to_owned());
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let err = Daemon::builder(&app(), &config)
        .stores(move || {
            let flag = Arc::clone(&flag);
            async move {
                *flag.lock().expect("flag") = true;
                Ok(())
            }
        })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
        .expect_err("endpoint");
    assert!(matches!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::EndpointFailed { .. })
    ));
    assert_eq!(err.code().wire(), "RUNTIME.ENDPOINT_FAILED");
    let transport = err
        .source()
        .unwrap()
        .downcast_ref::<sc_error::Error>()
        .expect("structured transport error");
    assert_eq!(transport.code(), sc_transport::codes::INVALID_ENDPOINT);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&err.to_json()).unwrap()["cause"][0]["hints"],
        serde_json::to_value(transport.fields().hints).unwrap()
    );
    let cause = err.to_json();
    assert!(cause.contains("not-an-endpoint"), "{cause}");
    assert!(cause.contains(transport.code().wire()), "{cause}");
    assert_ne!(cause, transport.to_string());
    assert!(!*called.lock().expect("flag"));
}

#[tokio::test]
async fn reserved_health_route_is_route_conflict() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = rooted_config(dir.path());
    let err = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new().route("/health", axum::routing::get(|| async { "nope" })))
        .run()
        .await
        .expect_err("overlap");
    assert!(
        matches!(
            crate::RuntimeError::of(&err),
            Some(crate::RuntimeError::RouteConflict { .. })
        ),
        "{err:?}"
    );
    assert_eq!(err.code().wire(), "RUNTIME.ROUTE_CONFLICT");
    assert_eq!(
        err.fields().hints.join(" "),
        "remove /health from the project router"
    );
}

#[tokio::test]
async fn busy_tcp_port_is_bind_failed() {
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    config.endpoint_flag = Some(format!("tcp:{addr}"));
    let err = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
        .expect_err("bind");
    assert!(matches!(
        crate::RuntimeError::of(&err),
        Some(crate::RuntimeError::BindFailed { .. })
    ));
    assert_eq!(err.code().wire(), "RUNTIME.BIND_FAILED");
    let transport = err
        .source()
        .unwrap()
        .downcast_ref::<sc_error::Error>()
        .expect("structured transport error");
    assert_eq!(transport.code(), sc_transport::codes::BIND);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&err.to_json()).unwrap()["cause"][0]["hints"],
        serde_json::to_value(transport.fields().hints).unwrap()
    );
    let cause = err.to_json();
    assert!(cause.contains(transport.code().wire()), "{cause}");
    assert!(cause.contains(&addr.to_string()), "{cause}");
    match sc_transport::TransportError::of(transport) {
        Some(sc_transport::TransportError::Bind { endpoint }) => {
            assert!(
                endpoint.to_string().contains(&addr.to_string()),
                "{endpoint}"
            );
            assert!(
                !std::error::Error::source(transport)
                    .expect("transport source")
                    .to_string()
                    .is_empty()
            );
        }
        other => panic!("expected TransportError::Bind, got {other:?}"),
    }
    drop(listener);
}

#[tokio::test]
async fn shutdown_drain_is_bounded() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = rooted_config(dir.path());
    let (ready_tx, ready_rx) = oneshot::channel();
    let stop_tx = tokio_util::sync::CancellationToken::new();
    let stop_rx = stop_tx.clone();
    let (entered, started) = oneshot::channel();
    let started_for_route = Arc::new(Mutex::new(Some(entered)));
    let (_release_handler, handler_release) = tokio::sync::watch::channel(false);
    let drain_entered = Arc::new(tokio::sync::Notify::new());
    let (expire_drain, drain_expired) = tokio::sync::watch::channel(false);
    let mut control = RunControl::detached();
    control.drain_test = Some(crate::router::DrainTestControl {
        entered: drain_entered.clone(),
        expired: drain_expired,
    });
    let logger = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
        sc_observability_types::ServiceName::new("drain-regression").expect("service"),
    ));
    let injected = logger.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_for_route = cancelled.clone();
    let task = tokio::spawn(async move {
        Daemon::builder(&app(), &config)
            .logger(injected)
            .stores(|| async { Ok(()) })
            .routes(move |()| {
                let started_for_route = Arc::clone(&started_for_route);
                OpenApiRouter::new().route(
                    "/hang",
                    axum::routing::get(move || {
                        let started_for_route = Arc::clone(&started_for_route);
                        let cancelled = cancelled_for_route.clone();
                        let mut handler_release = handler_release.clone();
                        async move {
                            let _cancelled = CancelOnDrop(cancelled);
                            started_for_route
                                .lock()
                                .expect("handler readiness")
                                .take()
                                .expect("one request")
                                .send(())
                                .expect("handler started");
                            handler_release
                                .wait_for(|released| *released)
                                .await
                                .expect("handler release");
                            "late response"
                        }
                    }),
                )
            })
            .shutdown_on(stop_rx)
            .with_control(control)
            .run_with_cleanup_and_bound(
                move |ep| {
                    let _ = ready_tx.send(ep);
                },
                || async {},
            )
            .await
    });
    let endpoint = hexide_testing::await_guarded(ready_rx, &"daemon startup hung")
        .await
        .expect("daemon ready");
    let client = reqwest::Client::builder()
        .connect_timeout(hexide_testing::HANG_GUARD)
        .timeout(hexide_testing::HANG_GUARD);
    let (client, url) = match &endpoint {
        sc_transport::Endpoint::Tcp(address) => (client, format!("http://{address}/hang")),
        #[cfg(unix)]
        sc_transport::Endpoint::Uds(path) => (
            client.unix_socket(path.clone()),
            "http://localhost/hang".into(),
        ),
        other => panic!("unsupported test endpoint: {other}"),
    };
    let client = client.build().expect("client");
    let request = tokio::spawn(async move {
        client
            .get(url)
            .send()
            .await
            .expect("HTTP response")
            .json::<serde_json::Value>()
            .await
    });
    hexide_testing::await_guarded(started, &"handler startup hung")
        .await
        .expect("handler started");
    stop_tx.cancel();
    hexide_testing::await_guarded(drain_entered.notified(), &"daemon did not start draining").await;
    expire_drain.send(true).expect("expire held handler drain");
    let joined = hexide_testing::await_guarded(task, &"drain hung").await;
    joined.expect("join").expect("shutdown");
    let body = hexide_testing::await_guarded(request, &"request response hung")
        .await
        .expect("request joined")
        .expect("timeout envelope");
    assert_eq!(body["error"]["code"], "RUNTIME.DRAIN_TIMEOUT");
    assert!(
        cancelled.load(Ordering::SeqCst),
        "handler future must be dropped"
    );
    #[cfg(unix)]
    if let sc_transport::Endpoint::Uds(path) = endpoint {
        assert!(!path.exists(), "socket removed after drain");
    }
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join("daemon.lock"))
        .expect("instance lock file remains");
    assert!(
        lock_file.try_lock().is_ok(),
        "instance lock released after drain"
    );
    let events = logger.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].action.as_str(), "request.start");
    assert_eq!(events[1].action.as_str(), "request.error");
    assert_eq!(events[0].request_id, events[1].request_id);
    assert_eq!(events[1].fields["status"], 503);
    assert_eq!(events[1].fields["deadline_remaining_ms"], 0);
    assert_eq!(
        events[1].outcome.as_ref().expect("outcome").as_str(),
        "timeout"
    );
    let diagnostic = events[1].diagnostic.as_ref().expect("diagnostic");
    assert_eq!(diagnostic.code.as_str(), "RUNTIME.DRAIN_TIMEOUT");
    assert_eq!(diagnostic.message, crate::codes::DRAIN_TIMEOUT.message());
    let sc_observability_types::Remediation::Recoverable { steps } = &diagnostic.remediation else {
        panic!("expected drain recovery");
    };
    assert_eq!(steps.first_step(), Some(crate::codes::DRAIN_TIMEOUT.hint()));
}

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn daemon_config_deserializes() {
    let config: DaemonConfig = serde_json::from_str(
        r#"{
            "endpoint": "tcp:127.0.0.1:9",
            "instance_root": "instance",
            "tcp_port": 9,
            "endpoint_flag": "uds:sock",
            "allowed_hosts": ["app.example", "[::1]:8080"],
            "ui_dir": "ui"
        }"#,
    )
    .expect("json");
    assert_eq!(
        config.transport.endpoint.as_deref(),
        Some("tcp:127.0.0.1:9")
    );
    assert_eq!(
        config.transport.instance_root.as_deref(),
        Some(std::path::Path::new("instance"))
    );
    assert_eq!(config.transport.tcp_port, Some(9));
    assert_eq!(config.endpoint_flag.as_deref(), Some("uds:sock"));
    assert_eq!(config.allowed_hosts, ["app.example", "[::1]:8080"]);
    assert_eq!(config.ui_dir.as_deref(), Some(std::path::Path::new("ui")));
}

#[test]
fn error_is_a_std_error() {
    fn assert_bounds<T: std::error::Error + Send + Sync + 'static>() {}
    assert_bounds::<RuntimeError>();
}

const _: fn() = || {
    fn assert_bounds<T: Clone + PartialEq + Eq>() {}
    assert_bounds::<RuntimeError>();
};

mod lifecycle;

mod observability_http;
mod phase_c_hooks;

#[tokio::test]
async fn mcp_retains_the_consumers_configured_body_limit() {
    use crate::testing::DaemonFixture;
    use axum::http::StatusCode;
    let config = DaemonConfig {
        endpoint_flag: Some("tcp:127.0.0.1:0".into()),
        ..DaemonConfig::default()
    };
    for limit in [64, 4096] {
        let fixture = DaemonFixture::start_with(
            crate::Daemon::builder(&app(), &(config.clone()))
                .stores(|| async { Ok(()) })
                .routes(|_| OpenApiRouter::new())
                .mcp(move |stores| {
                    let mut service = demo_service(stores);
                    service.config.max_request_body_bytes = limit;
                    service
                }),
            || async {},
        )
        .await
        .expect("MCP fixture");
        let address = fixture.endpoint_str();
        let address = address.strip_prefix("tcp:").expect("actual TCP endpoint");
        let response = reqwest::Client::new().post(format!("http://{address}/mcp"))
            .timeout(hexide_testing::HANG_GUARD)
            .header("accept", "application/json, text/event-stream")
            .json(&serde_json::json!({"jsonrpc":"2.0", "id":1, "method":"tools/list", "params":{"padding":"x".repeat(128)}}))
            .send().await.expect("MCP response");
        if limit == 64 {
            assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
            let error: serde_json::Value =
                response.json().await.expect("fixed JSON-RPC size error");
            assert_eq!(
                error["error"]["message"],
                "MCP request body cannot be read within its configured limit"
            );
        } else {
            assert_ne!(
                response.status(),
                StatusCode::PAYLOAD_TOO_LARGE,
                "consumer can raise its service limit"
            );
        }
        fixture.shutdown().await.expect("shutdown");
    }
}
