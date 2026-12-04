#![cfg(test)]
//! Crate tests that need the private shutdown trigger or a known instance root.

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
        config.endpoint_flags = vec![format!("uds:{}", root.join("daemon.sock").display())];
    }
    #[cfg(windows)]
    {
        let addr = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0));
        config.endpoint_flags = vec![format!("tcp:{addr}")];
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
            .with_control(RunControl::detached(Some(stop_rx)))
            .run_with_cleanup_and_bound(
                move |ep| {
                    let _ = ready_tx.send(ep[0].clone());
                },
                || async {},
            )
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
                .with_control(RunControl::detached(Some(stop_rx)))
                .run_with_cleanup_and_bound(
                    move |ep| {
                        let _ = ready_tx.send(ep[0].clone());
                    },
                    || async {},
                )
                .await
        }
    });
    let _endpoint = ready_rx.await.expect("holder ready");
    let mut contender_config = config.clone();
    contender_config.endpoint_flags = vec!["tcp:127.0.0.1:0".into()];
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let err = Daemon::builder(&app(), &contender_config)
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
    assert!(err.kind() == crate::RuntimeErrorKind::LockHeld);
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
    config.endpoint_flags = vec![format!("uds:{}", endpoint.display())];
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
    assert_eq!(err.kind(), crate::RuntimeErrorKind::StoresFailed);
    let _code: &'static str = err.code();
    let _message: String = err.message().to_owned();
    let _remediation: String = err.remediation().to_owned();
    let _cause: Option<String> = err.cause().map(str::to_owned);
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
    assert!(err.kind() == crate::RuntimeErrorKind::InstanceFailed);
    assert_ne!(err.kind(), crate::RuntimeErrorKind::LockHeld);
    assert!(!*called.lock().expect("flag"));
}

#[tokio::test]
async fn bad_endpoint_does_not_bind() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    config.endpoint_flags = vec!["not-an-endpoint".to_owned()];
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
    assert!(err.kind() == crate::RuntimeErrorKind::EndpointFailed);
    assert_eq!(err.code(), "RUNTIME.ENDPOINT_FAILED");
    let transport = err.transport().expect("structured transport error");
    assert_eq!(transport.code(), sc_transport::CODE_INVALID_ENDPOINT);
    assert_eq!(err.remediation(), transport.recovery());
    let cause = err.cause().expect("cause");
    assert!(cause.contains("not-an-endpoint"), "{cause}");
    assert!(cause.contains(transport.code()), "{cause}");
    assert_ne!(cause, transport.to_string());
    assert!(!*called.lock().expect("flag"));
    assert!(!dir.path().join("daemon.lock").exists());
}

#[tokio::test]
async fn duplicate_endpoints_fail_before_lock_and_stores() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    config.endpoint_flags = vec!["tcp:127.0.0.1:9001".into(), "tcp:127.0.0.1:9001".into()];
    let called = Arc::new(Mutex::new(false));
    let flag = Arc::clone(&called);
    let error = Daemon::builder(&app(), &config)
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
        .expect_err("duplicate endpoint");
    assert_eq!(error.kind(), crate::RuntimeErrorKind::EndpointFailed);
    assert_eq!(
        error.transport().expect("transport").code(),
        sc_transport::CODE_DUPLICATE_ENDPOINT
    );
    assert!(!*called.lock().expect("flag"));
    assert!(!dir.path().join("daemon.lock").exists());
}

#[tokio::test]
async fn daemon_serves_the_same_router_on_tcp_and_uds_once_each() {
    let dir = tempfile::tempdir().expect("root");
    let mut config = rooted_config(dir.path());
    #[cfg(unix)]
    {
        config.endpoint_flags = vec![
            "tcp:127.0.0.1:0".into(),
            format!("uds:{}", dir.path().join("second.sock").display()),
        ];
    }
    #[cfg(windows)]
    {
        let first = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("first");
        let second =
            std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("second");
        config.endpoint_flags = vec![
            format!("tcp:{}", first.local_addr().expect("first address")),
            format!("tcp:{}", second.local_addr().expect("second address")),
        ];
        drop((first, second));
    }
    let (bound_tx, bound_rx) = oneshot::channel();
    let (stop_tx, stop_rx) = oneshot::channel();
    let callback_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback_count_in_run = Arc::clone(&callback_count);
    let task = tokio::spawn(async move {
        Daemon::builder(&app(), &config)
            .stores(|| async { Ok(()) })
            .routes(|()| {
                OpenApiRouter::new()
                    .route("/shared", axum::routing::get(|| async { "same router" }))
            })
            .with_control(RunControl::detached(Some(stop_rx)))
            .run_with_cleanup_and_bound(
                move |endpoints| {
                    callback_count_in_run.fetch_add(1, Ordering::SeqCst);
                    let _ = bound_tx.send(endpoints.to_vec());
                },
                || async {},
            )
            .await
    });
    let endpoints = tokio::time::timeout(crate::constants::HANG_GUARD, bound_rx)
        .await
        .expect("bound callback")
        .expect("bound endpoints");
    assert_eq!(endpoints.len(), 2);
    assert_eq!(callback_count.load(Ordering::SeqCst), 1);
    for endpoint in &endpoints {
        let client = reqwest::Client::builder().timeout(crate::constants::HANG_GUARD);
        let (client, url) = match endpoint {
            sc_transport::Endpoint::Tcp(address) => {
                assert_ne!(address.port(), 0);
                (client, format!("http://{address}/shared"))
            }
            #[cfg(unix)]
            sc_transport::Endpoint::Uds(path) => (
                client.unix_socket(path.clone()),
                "http://localhost/shared".to_owned(),
            ),
            other => panic!("unsupported endpoint: {other}"),
        };
        let response = client
            .build()
            .expect("client")
            .get(url)
            .send()
            .await
            .expect("request");
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.text().await.expect("body"), "same router");
    }
    stop_tx.send(()).expect("stop");
    task.await.expect("join").expect("serve");
    for endpoint in &endpoints {
        let client = reqwest::Client::builder().timeout(crate::constants::HANG_GUARD);
        let (client, url) = match endpoint {
            sc_transport::Endpoint::Tcp(address) => (client, format!("http://{address}/shared")),
            #[cfg(unix)]
            sc_transport::Endpoint::Uds(path) => (
                client.unix_socket(path.clone()),
                "http://localhost/shared".to_owned(),
            ),
            other => panic!("unsupported endpoint: {other}"),
        };
        assert!(
            client
                .build()
                .expect("client")
                .get(url)
                .send()
                .await
                .is_err()
        );
    }
}

#[cfg(unix)]
#[tokio::test]
async fn second_bind_failure_drops_the_first_listener_before_cleanup() {
    let held = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("held");
    let held_addr = held.local_addr().expect("held address");
    let dir = tempfile::tempdir().expect("root");
    let mut config = rooted_config(dir.path());
    let first_path = dir.path().join("first.sock");
    config.endpoint_flags = vec![
        format!("uds:{}", first_path.display()),
        format!("tcp:{held_addr}"),
    ];
    let callback_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback_count_in_run = Arc::clone(&callback_count);
    let error = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .run_with_cleanup_and_bound(
            move |_| {
                callback_count_in_run.fetch_add(1, Ordering::SeqCst);
            },
            || async {},
        )
        .await
        .expect_err("second bind must fail");
    assert_eq!(error.kind(), crate::RuntimeErrorKind::BindFailed);
    assert_eq!(callback_count.load(Ordering::SeqCst), 0);
    assert!(
        !first_path.exists(),
        "first UDS listener was released on rollback"
    );
}

#[cfg(windows)]
#[tokio::test]
async fn second_bind_failure_drops_the_first_listener_before_cleanup() {
    let probe = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("probe");
    let first_addr = probe.local_addr().expect("first address");
    drop(probe);
    let held = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("held");
    let held_addr = held.local_addr().expect("held address");
    let dir = tempfile::tempdir().expect("root");
    let mut config = rooted_config(dir.path());
    config.endpoint_flags = vec![format!("tcp:{first_addr}"), format!("tcp:{held_addr}")];
    let callback_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback_count_in_run = Arc::clone(&callback_count);
    let cleanup_saw_released_listener = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cleanup_check = Arc::clone(&cleanup_saw_released_listener);
    let error = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .run_with_cleanup_and_bound(
            move |_| {
                callback_count_in_run.fetch_add(1, Ordering::SeqCst);
            },
            move || async move {
                cleanup_check.store(
                    std::net::TcpListener::bind(first_addr).is_ok(),
                    Ordering::SeqCst,
                );
            },
        )
        .await
        .expect_err("second bind must fail");
    assert_eq!(error.kind(), crate::RuntimeErrorKind::BindFailed);
    assert_eq!(callback_count.load(Ordering::SeqCst), 0);
    assert!(
        cleanup_saw_released_listener.load(Ordering::SeqCst),
        "first TCP listener was released before cleanup"
    );
}

#[tokio::test]
async fn configured_body_limit_rejects_an_oversized_json_request() {
    use crate::testing::DaemonFixture;
    use axum::{Json, routing::post};

    let config = DaemonConfig {
        endpoint_flags: vec!["tcp:127.0.0.1:0".into()],
        limits: crate::ServeLimits {
            body_limit_bytes: 24,
            ..crate::ServeLimits::default()
        },
        ..DaemonConfig::default()
    };
    let fixture = DaemonFixture::start_with(
        Daemon::builder(&app(), &config)
            .stores(|| async { Ok(()) })
            .routes(|_| {
                OpenApiRouter::new().route(
                    "/echo",
                    post(|Json(body): Json<serde_json::Value>| async move { Json(body) }),
                )
            }),
        || async {},
    )
    .await
    .expect("fixture");
    let address = fixture.endpoint_str();
    let address = address.strip_prefix("tcp:").expect("TCP endpoint");
    let response = reqwest::Client::new()
        .post(format!("http://{address}/echo"))
        .timeout(crate::constants::HANG_GUARD)
        .json(&serde_json::json!({"payload":"larger than the configured body limit"}))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);
    fixture.shutdown().await.expect("shutdown");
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
        err.kind() == crate::RuntimeErrorKind::RouteConflict,
        "{err:?}"
    );
    assert_eq!(err.code(), "RUNTIME.ROUTE_CONFLICT");
    assert_eq!(
        err.remediation(),
        "remove GET /health, GET /openapi.json, GET /metrics, or /mcp from the project router"
    );
}

#[tokio::test]
async fn busy_tcp_port_is_bind_failed() {
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = rooted_config(dir.path());
    config.endpoint_flags = vec![format!("tcp:{addr}")];
    let err = Daemon::builder(&app(), &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
        .expect_err("bind");
    assert!(err.kind() == crate::RuntimeErrorKind::BindFailed);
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
    let mut config = rooted_config(dir.path());
    config.endpoint_flags = vec!["tcp:127.0.0.1:0".into(), "tcp:0.0.0.0:0".into()];
    let (ready_tx, ready_rx) = oneshot::channel();
    let (stop_tx, stop_rx) = oneshot::channel();
    let (entered, started) = oneshot::channel();
    let started_for_route = Arc::new(Mutex::new(Some(entered)));
    let (_release_handler, handler_release) = tokio::sync::watch::channel(false);
    let drain_entered = Arc::new(tokio::sync::Notify::new());
    let (expire_drain, drain_expired) = tokio::sync::watch::channel(false);
    let mut control = RunControl::detached(Some(stop_rx));
    control.drain = crate::constants::DRAIN_TIMEOUT;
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
            .with_control(control)
            .run_with_cleanup_and_bound(
                move |ep| {
                    let _ = ready_tx.send(ep.to_vec());
                },
                || async {},
            )
            .await
    });
    let endpoints = match tokio::time::timeout(crate::constants::HANG_GUARD, ready_rx).await {
        Ok(Ok(endpoints)) => endpoints,
        Ok(Err(_)) => {
            let startup_error = task
                .await
                .expect("daemon startup task joined")
                .expect_err("startup failed before the bound callback");
            panic!("daemon startup failed before binding: {startup_error}");
        }
        Err(_) => panic!("daemon startup hung before the bound callback"),
    };
    let endpoint = endpoints[0].clone();
    let other_endpoint = endpoints[1].clone();
    let sc_transport::Endpoint::Tcp(other_address) = other_endpoint else {
        unreachable!("test config uses TCP endpoints")
    };
    let other_loopback =
        std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, other_address.port()));
    std::net::TcpStream::connect_timeout(&other_loopback, crate::constants::HANG_GUARD)
        .expect("second listener is accepting connections");
    let client = reqwest::Client::builder()
        .connect_timeout(crate::constants::HANG_GUARD)
        .timeout(crate::constants::HANG_GUARD);
    let (client, url) = match &endpoint {
        sc_transport::Endpoint::Tcp(address) => (client, format!("http://{address}/hang")),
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
    tokio::time::timeout(crate::constants::HANG_GUARD, started)
        .await
        .expect("handler startup hung")
        .expect("handler started");
    let _ = stop_tx.send(());
    tokio::time::timeout(crate::constants::HANG_GUARD, drain_entered.notified())
        .await
        .expect("daemon did not start draining");
    expire_drain.send(true).expect("expire held handler drain");
    let joined = tokio::time::timeout(crate::constants::HANG_GUARD, task)
        .await
        .expect("drain hung");
    joined.expect("join").expect("shutdown");
    let body = tokio::time::timeout(crate::constants::HANG_GUARD, request)
        .await
        .expect("request response hung")
        .expect("request joined")
        .expect("timeout envelope");
    assert_eq!(body["error"]["code"], "RUNTIME.DRAIN_TIMEOUT");
    assert!(
        std::net::TcpStream::connect_timeout(&other_loopback, crate::constants::HANG_GUARD)
            .is_err(),
        "second listener stopped with the first"
    );
    assert!(
        cancelled.load(Ordering::SeqCst),
        "handler future must be dropped"
    );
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
        r#"{"endpoint":"tcp:127.0.0.1:9","instance_root":"instance","tcp_port":9,"endpoint_flags":["uds:sock"],"limits":{"request_timeout":"5s","drain_timeout":"7ms","body_limit_bytes":4096}}"#,
    )
    .expect("json");
    assert_eq!(
        config.limits.request_timeout,
        std::time::Duration::from_secs(5)
    );
    assert_eq!(
        config.limits.drain_timeout,
        std::time::Duration::from_millis(7)
    );
    assert_eq!(config.limits.body_limit_bytes, 4096);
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
        endpoint_flags: vec!["tcp:127.0.0.1:0".into()],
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
            .timeout(crate::constants::HANG_GUARD)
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
