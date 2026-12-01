//! Crate tests that need the private shutdown trigger or a known instance root.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
    let (stop_tx, stop_rx) = oneshot::channel();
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
                    let mut probe = fd_lock::RwLock::new(file);
                    assert!(
                        probe.try_write().is_err(),
                        "daemon.lock must already be held"
                    );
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
            .with_control(RunControl::detached(Some(ready_tx), Some(stop_rx)))
            .run()
            .await
    });
    let _endpoint = ready_rx.await.expect("daemon ready");
    let seen = order.lock().expect("order").clone();
    assert_eq!(seen.first().copied(), Some("stores"));
    assert_eq!(seen.len(), 3);
    assert!(seen.contains(&"routes"));
    assert!(seen.contains(&"mcp"));
    let _ = stop_tx.send(());
    task.await.expect("join").expect("run");
}

#[tokio::test]
async fn lock_contention_skips_stores() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = rooted_config(dir.path());
    let (ready_tx, ready_rx) = oneshot::channel();
    let (stop_tx, stop_rx) = oneshot::channel();
    let held = tokio::spawn({
        let config = config.clone();
        async move {
            Daemon::builder(&app(), &config)
                .stores(|| async { Ok(()) })
                .routes(|()| OpenApiRouter::new())
                .with_control(RunControl::detached(Some(ready_tx), Some(stop_rx)))
                .run()
                .await
        }
    });
    let _endpoint = ready_rx.await.expect("holder ready");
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
    assert!(matches!(err, RuntimeError::LockHeld { .. }));
    assert_eq!(err.code(), "RUNTIME.LOCK_HELD");
    assert!(!*called.lock().expect("flag"));
    let _ = stop_tx.send(());
    held.await.expect("join").expect("holder");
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
            Err(RuntimeError::stores_failed(
                "STORE.OPEN",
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
    match err {
        RuntimeError::StoresFailed {
            code,
            message,
            remediation,
            cause,
        } => {
            let _code: &'static str = code;
            let _message: String = message;
            let _remediation: String = remediation;
            let _cause: Option<String> = cause;
            assert_eq!(_code, "STORE.OPEN");
            assert_eq!(_message, "the store did not open");
            assert_eq!(_remediation, "check the database path");
            assert_eq!(_cause.as_deref(), Some("disk full"));
        }
        other => panic!("expected StoresFailed, got {other}"),
    }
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
    assert!(matches!(err, RuntimeError::InstanceFailed { .. }));
    assert!(!matches!(err, RuntimeError::LockHeld { .. }));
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
    assert!(matches!(err, RuntimeError::EndpointFailed { .. }));
    assert_eq!(err.code(), "RUNTIME.ENDPOINT_FAILED");
    let transport = err.transport().expect("structured transport error");
    assert_eq!(transport.code(), sc_transport::CODE_INVALID_ENDPOINT);
    assert_eq!(err.remediation(), transport.recovery());
    let cause = err.cause().expect("cause");
    assert!(cause.contains("not-an-endpoint"), "{cause}");
    assert!(cause.contains(transport.code()), "{cause}");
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
    assert!(matches!(err, RuntimeError::RouteConflict { .. }), "{err:?}");
    assert_eq!(err.code(), "RUNTIME.ROUTE_CONFLICT");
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
    assert!(matches!(err, RuntimeError::BindFailed { .. }));
    assert_eq!(err.code(), "RUNTIME.BIND_FAILED");
    let transport = err.transport().expect("structured transport error");
    assert_eq!(transport.code(), sc_transport::CODE_BIND);
    assert_eq!(err.remediation(), transport.recovery());
    let cause = err.cause().expect("cause");
    assert!(cause.contains(transport.code()), "{cause}");
    assert!(cause.contains(&addr.to_string()), "{cause}");
    match transport {
        sc_transport::TransportError::Bind {
            endpoint, cause, ..
        } => {
            assert!(
                endpoint.to_string().contains(&addr.to_string()),
                "{endpoint}"
            );
            assert!(!cause.as_str().is_empty());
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
    let (stop_tx, stop_rx) = oneshot::channel();
    let started = Arc::new(tokio::sync::Notify::new());
    let mut control = RunControl::detached(Some(ready_tx), Some(stop_rx));
    control.drain = Duration::from_millis(200);
    let started_for_route = Arc::clone(&started);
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
                        async move {
                            let _cancelled = CancelOnDrop(cancelled);
                            started_for_route.notify_one();
                            std::future::pending::<&'static str>().await
                        }
                    }),
                )
            })
            .with_control(control)
            .run()
            .await
    });
    let endpoint = ready_rx.await.expect("daemon ready");
    let client = sc_transport::Client::new(endpoint).expect("client");
    let request = tokio::spawn(async move { client.get::<serde_json::Value>("/hang").await });
    tokio::time::timeout(Duration::from_secs(1800), started.notified())
        .await
        .expect("handler never started");
    // Pause only after the real socket handshake; the drain deadline then
    // advances under Tokio's controlled clock instead of host scheduling.
    tokio::time::pause();
    let _ = stop_tx.send(());
    // A wall-clock watchdog is only a hang guard. A Tokio timeout here would
    // auto-advance along with the test clock and could fire during socket I/O.
    let (cancel_guard, guard_cancelled) = std::sync::mpsc::channel();
    let (guard_fired, guard_expired) = oneshot::channel();
    let guard = std::thread::spawn(move || {
        if guard_cancelled
            .recv_timeout(Duration::from_secs(1800))
            .is_err()
        {
            let _ = guard_fired.send(());
        }
    });
    let mut task = task;
    let joined = tokio::select! {
        result = &mut task => result,
        _ = guard_expired => {
            task.abort();
            let _ = task.await;
            panic!("daemon did not finish draining; handler cancelled: {}; events: {:?}",
                cancelled.load(Ordering::SeqCst), logger.events());
        }
    };
    let _ = cancel_guard.send(());
    guard.join().expect("watchdog joined");
    joined.expect("join").expect("shutdown");
    let body = request
        .await
        .expect("request joined")
        .expect("timeout envelope");
    assert_eq!(body["error"]["code"], "RUNTIME.DRAIN_TIMEOUT");
    assert!(
        cancelled.load(Ordering::SeqCst),
        "handler future must be dropped"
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
    assert_eq!(
        events[1]
            .diagnostic
            .as_ref()
            .expect("diagnostic")
            .code
            .as_str(),
        "RUNTIME.DRAIN_TIMEOUT"
    );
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
        r#"{"endpoint":"tcp:127.0.0.1:9","instance_root":"instance","tcp_port":9,"endpoint_flag":"uds:sock"}"#,
    )
    .expect("json");
    let _ = Daemon::builder(&app(), &config);
}

#[test]
fn error_is_a_std_error() {
    fn assert_bounds<T: std::error::Error + Send + Sync + 'static>() {}
    assert_bounds::<RuntimeError>();
}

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
        let fixture = DaemonFixture::start_with_mcp(
            &app(),
            config.clone(),
            || async { Ok(()) },
            |_| OpenApiRouter::new(),
            move |stores| {
                let mut service = demo_service(stores);
                service.config.max_request_body_bytes = limit;
                service
            },
        )
        .await
        .expect("MCP fixture");
        let address = fixture.endpoint_str();
        let address = address.strip_prefix("tcp:").expect("actual TCP endpoint");
        let response = reqwest::Client::new().post(format!("http://{address}/mcp"))
            .timeout(Duration::from_secs(5))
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
