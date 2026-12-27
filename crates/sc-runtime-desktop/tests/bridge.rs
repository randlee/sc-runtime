use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Json, Router, middleware,
    routing::{get, post},
};
use sc_command::{Envelope, observability::NoopCanonicalLog};
use sc_error::Error;
use sc_runtime::{Daemon, DaemonConfig, RuntimeError, testing::DaemonFixture};
use sc_runtime_desktop::Bridge;
use sc_transport::{AppName, Client, Endpoint, codes};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use utoipa_axum::router::OpenApiRouter;

// Test-owned codes preserve the original host-error vectors during the API replacement.
mod host_errors {
    sc_error::error_codes! {
        classes {
            UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
            INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
        }
        LOCK_HELD(detail) wire "RUNTIME.LOCK_HELD" => UNAVAILABLE, Error, "{detail}", "";
        STORE_FAILED(detail) wire "STORE.FAILED" => UNAVAILABLE, Error, "{detail}", "";
        UNEXPECTED_HOST(detail) wire "TEST.UNEXPECTED_HOST" => INTERNAL, Error, "{detail}", "";
        HOST_FAILED(detail) wire "TEST.HOST_FAILED" => UNAVAILABLE, Error, "{detail}", "";
    }
}

fn config(root: &std::path::Path) -> DaemonConfig {
    let mut config = DaemonConfig::default();
    config.transport.instance_root = Some(root.into());
    #[cfg(windows)]
    {
        config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    }
    config
}

fn app() -> AppName {
    AppName::new("desktop-test").expect("app")
}

#[test]
fn daemon_not_running_transport_code_maps_to_unavailable() {
    let error = codes::daemon_not_running("tcp:127.0.0.1:9")
        .with_source(std::io::Error::other("connection refused"));
    assert_eq!(error.class(), host_errors::UNAVAILABLE);
    assert_eq!(error.code().wire(), codes::DAEMON_NOT_RUNNING.wire());
}

fn routes() -> OpenApiRouter {
    Router::new()
        .route(
            "/ops/widget.echo",
            post(|Json(input): Json<Value>| async move { Json(Envelope::success(input)) }),
        )
        .route("/ops/widget.broken", post(|| async { "invalid json" }))
        .into()
}

async fn fixture() -> DaemonFixture {
    let temp = tempfile::tempdir().expect("temp");
    DaemonFixture::start_with(
        Daemon::builder(&app(), &config(temp.path()))
            .logger(Arc::new(NoopCanonicalLog::named_or_default("desktop-test")))
            .stores(|| async { Ok(()) })
            .routes(|()| routes()),
        || async {},
    )
    .await
    .expect("fixture")
}

async fn host(
    root: std::path::PathBuf,
    stop: CancellationToken,
    bound: Box<dyn FnOnce(Endpoint) + Send>,
) -> Result<(), Error> {
    Daemon::builder(&app(), &config(&root))
        .logger(Arc::new(NoopCanonicalLog::named_or_default("desktop-test")))
        .stores(|| async { Ok(()) })
        .routes(|()| routes())
        .shutdown_on(stop)
        .run_with_cleanup_and_bound(bound, || async {})
        .await
        .map_err(startup_error)
}

fn startup_error(error: RuntimeError) -> Error {
    let code = match error.code() {
        "RUNTIME.LOCK_HELD" => host_errors::LOCK_HELD,
        "STORE.FAILED" => host_errors::STORE_FAILED,
        other => panic!("unexpected runtime failure in host fixture: {other}: {error}"),
    };
    let mut result = Error::from_code(code, error.message()).with_hint(error.remediation());
    if let Some(cause) = error.cause() {
        result = result.with_field("cause", cause);
    }
    result
}

// A real HTTP peer for controlled status/invalid-body responses and path observation.
// Lifecycle/locking tests above and below use the production daemon, not this router.
async fn http(router: Router) -> (Endpoint, CancellationToken, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listen");
    let endpoint = Endpoint::Tcp(listener.local_addr().expect("address"));
    let stop = CancellationToken::new();
    let done = stop.clone();
    let task = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(done.cancelled_owned())
            .await
            .expect("serve");
    });
    (endpoint, stop, task)
}

struct Unavailable {
    endpoint: Endpoint,
    _root: tempfile::TempDir,
    #[cfg(windows)]
    _socket: socket2::Socket,
}

fn absent() -> Unavailable {
    let root = tempfile::tempdir().expect("absent endpoint root");
    #[cfg(unix)]
    let endpoint = Endpoint::Uds(root.path().join("not-bound.sock"));
    #[cfg(windows)]
    let (socket, endpoint) = {
        // Windows rejects connections to a bound non-listening socket; retain
        // ownership of its port for the entire test, without close/rebind.
        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::STREAM,
            Some(socket2::Protocol::TCP),
        )
        .expect("socket");
        socket
            .bind(
                &"127.0.0.1:0"
                    .parse::<std::net::SocketAddr>()
                    .expect("address")
                    .into(),
            )
            .expect("bind");
        let endpoint = Endpoint::Tcp(
            socket
                .local_addr()
                .expect("address")
                .as_socket()
                .expect("TCP"),
        );
        (socket, endpoint)
    };
    Unavailable {
        endpoint,
        _root: root,
        #[cfg(windows)]
        _socket: socket,
    }
}

#[tokio::test]
async fn attaches_to_a_running_daemon() {
    hexide_testing::await_guarded(
        async {
            let fixture = fixture().await;
            let (sent, mut received) = oneshot::channel();
            let bridge = Bridge::attach_or_host(fixture.endpoint().clone(), move |_, _| {
                let _ = sent.send(());
                async { Err(host_errors::unexpected_host("must not run")) }
            })
            .await
            .expect("attach");
            assert_eq!(
                received.try_recv(),
                Err(oneshot::error::TryRecvError::Closed)
            );
            assert_eq!(
                bridge.call("widget.echo", json!({"name":"a"})).await["data"],
                json!({"name":"a"})
            );
            assert_eq!(
                received.try_recv(),
                Err(oneshot::error::TryRecvError::Closed)
            );
            bridge.shutdown().await.expect("attached shutdown");
            assert!(fixture.client().get::<Value>("/health").await.is_ok());
            fixture.shutdown().await.expect("fixture shutdown");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn hosts_when_none_runs() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let endpoint = unavailable.endpoint.clone();
            let root = tempfile::tempdir().expect("root");
            let path = root.path().to_path_buf();
            let (sent, received) = oneshot::channel();
            let bridge = Bridge::attach_or_host(endpoint.clone(), move |stop, bound| {
                host(
                    path,
                    stop,
                    Box::new(move |endpoint| {
                        let _ = sent.send(endpoint.clone());
                        bound(endpoint);
                    }),
                )
            })
            .await
            .expect("host");
            let client = Client::new(received.await.expect("bound")).expect("client");
            let input = json!({"name":"a"});
            let direct: Value = client
                .post("/ops/widget.echo", &input)
                .await
                .expect("direct");
            assert_eq!(bridge.call("widget.echo", input).await, direct);
            bridge.shutdown().await.expect("shutdown");
            bridge.shutdown().await.expect("idempotent");
            let path = root.path().to_path_buf();
            let second = Bridge::attach_or_host(endpoint.clone(), move |stop, bound| {
                host(path, stop, bound)
            })
            .await
            .expect("same root lock released");
            second.shutdown().await.expect("second shutdown");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn host_preserves_structured_startup_error() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let expected = host_errors::lock_held("another daemon holds the instance lock")
                .with_field("cause", "lock held")
                .with_hint("connect to the running daemon")
                .with_source(std::io::Error::other("original host cause"));
            let returned = expected.clone();
            let error =
                Bridge::attach_or_host(unavailable.endpoint.clone(), move |_, bound| async move {
                    drop(bound);
                    Err(returned)
                })
                .await
                .err()
                .expect("host startup error");
            assert_eq!(error.to_json(), expected.to_json());
            assert_eq!(error.code().wire(), "RUNTIME.LOCK_HELD");
        },
        &"structured startup error",
    )
    .await
}

#[tokio::test]
async fn host_error_is_returned() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let endpoint = unavailable.endpoint.clone();
            let root = tempfile::tempdir().expect("root");
            let config = config(root.path());
            let expected = startup_error(RuntimeError::stores_failed(
                "STORE.FAILED",
                "stores failed\nverbatim",
                "retry",
                None,
            ));
            let error = Bridge::attach_or_host(endpoint.clone(), move |_, bound| async move {
                let result = Daemon::builder(&app(), &config)
                    .logger(Arc::new(NoopCanonicalLog::named_or_default("desktop-test")))
                    .stores(|| async {
                        Err::<(), _>(RuntimeError::stores_failed(
                            "STORE.FAILED",
                            "stores failed\nverbatim",
                            "retry",
                            None,
                        ))
                    })
                    .routes(|()| OpenApiRouter::new())
                    .run_with_cleanup_and_bound(bound, || async {})
                    .await;
                result.map_err(startup_error)
            })
            .await
            .err()
            .expect("host error");
            assert_eq!(error.code().wire(), "STORE.FAILED");
            assert_eq!(error.to_json(), expected.to_json());
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

// A private socket path stays unavailable after shutdown without a TCP port-reuse race.
#[cfg(unix)]
#[tokio::test]
async fn daemon_gone_is_an_envelope() {
    hexide_testing::await_guarded(
        async {
            let fixture = fixture().await;
            let bridge =
                Bridge::attach_or_host(fixture.endpoint().clone(), |_, _| async { unreachable!() })
                    .await
                    .expect("attach");
            fixture.shutdown().await.expect("stop");
            let result = bridge.call("widget.echo", json!({})).await;
            assert_eq!(result["ok"], false);
            assert_eq!(result["error"]["code"], "DAEMON.NOT_RUNNING");
            let _: Envelope<Value> = serde_json::from_value(result).expect("valid envelope");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn op_is_one_path_segment() {
    hexide_testing::await_guarded(
        async {
            let count = Arc::new(AtomicUsize::new(0));
            let seen = count.clone();
            let reserved = Router::new()
                .route("/health", get(|| async { Json(json!({"status":"ok"})) }))
                .route("/metrics", get(|| async { Json(json!({})) }))
                .route_layer(middleware::from_fn(
                    move |request, next: axum::middleware::Next| {
                        seen.fetch_add(1, Ordering::SeqCst);
                        async move { next.run(request).await }
                    },
                ));
            let operation = Arc::new(AtomicUsize::new(0));
            let seen = operation.clone();
            let router = reserved.route(
                "/ops/{op}",
                post(move || {
                    seen.fetch_add(1, Ordering::SeqCst);
                    async { Json(json!({"ok":false})) }
                }),
            );
            let (endpoint, stop, task) = http(router).await;
            let bridge = Bridge::attach_or_host(endpoint.clone(), |_, _| async { unreachable!() })
                .await
                .expect("attach");
            let before = count.load(Ordering::SeqCst);
            let invalid = bridge.call("../health", json!({})).await;
            assert_eq!(invalid["ok"], false);
            assert_eq!(invalid["error"]["code"], "INPUT.INVALID");
            assert_eq!(operation.load(Ordering::SeqCst), 0);
            assert_eq!(count.load(Ordering::SeqCst), before);
            let raw: Value = Client::new(endpoint)
                .expect("client")
                .post("/ops/..%2Fhealth", &json!({}))
                .await
                .expect("raw routed");
            assert_eq!(raw["ok"], false);
            assert_eq!(operation.load(Ordering::SeqCst), 1);
            assert_eq!(count.load(Ordering::SeqCst), before);
            stop.cancel();
            task.await.expect("stop");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn decode_failure_preserves_transport_code_and_context() {
    hexide_testing::await_guarded(
        async {
            let fixture = fixture().await;
            let bridge =
                Bridge::attach_or_host(fixture.endpoint().clone(), |_, _| async { unreachable!() })
                    .await
                    .expect("attach");
            let result = bridge.call("widget.broken", json!({})).await;
            assert_eq!(result["error"]["code"], "TRANSPORT.RESPONSE_DECODE");
            assert_eq!(
                result["error"]["details"]["endpoint"],
                fixture.endpoint().to_string()
            );
            assert_ne!(result["error"]["details"]["cause"], "");
            let _: Envelope<Value> = serde_json::from_value(result).expect("valid envelope");
            fixture.shutdown().await.expect("stop");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn before_binding_success_and_panic_are_errors() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let endpoint = unavailable.endpoint.clone();
            let error = Bridge::attach_or_host(endpoint.clone(), |_, bound| async {
                drop(bound);
                Ok(())
            })
            .await
            .err()
            .expect("before bind");
            assert_eq!(error.code().wire(), "DESKTOP.HOST_FAILED");
            assert_eq!(error.message(), "host stopped before binding");
            let error = Bridge::attach_or_host(endpoint.clone(), |_, _bound| async {
                panic!("host panic")
            })
            .await
            .err()
            .expect("panic");
            assert_eq!(error.code().wire(), "DESKTOP.HOST_FAILED");
            assert!(error.message().contains("host panic"), "{error}");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn probe_attaches_to_non_success_json_and_rejects_invalid_json() {
    hexide_testing::await_guarded(
        async {
            for valid in [true, false] {
                let router = Router::new().route(
                    "/health",
                    get(move || async move {
                        (
                            axum::http::StatusCode::SERVICE_UNAVAILABLE,
                            if valid { "{}" } else { "invalid" },
                        )
                    }),
                );
                let (endpoint, stop, task) = http(router).await;
                let (sent, mut received) = oneshot::channel();
                let result = Bridge::attach_or_host(endpoint, move |_, _| {
                    let _ = sent.send(());
                    async { Err(host_errors::unexpected_host("must not host")) }
                })
                .await;
                assert_eq!(
                    received.try_recv(),
                    Err(oneshot::error::TryRecvError::Closed)
                );
                if valid {
                    result
                        .expect("attach on any JSON status")
                        .shutdown()
                        .await
                        .expect("shutdown");
                } else {
                    match result {
                        Err(error) => assert_eq!(error.code().wire(), "TRANSPORT.RESPONSE_DECODE"),
                        Ok(_) => panic!("invalid JSON must fail"),
                    }
                }
                stop.cancel();
                task.await.expect("stop");
            }
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn shutdown_waits_and_preserves_host_failure() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let endpoint = unavailable.endpoint.clone();
            let peer = fixture().await;
            let reported = peer.endpoint().clone();
            let (cancelled, was_cancelled) = oneshot::channel();
            let (release, released) = oneshot::channel();
            let bridge = Bridge::attach_or_host(endpoint.clone(), move |stop, bound| async move {
                bound(reported);
                stop.cancelled().await;
                let _ = cancelled.send(());
                released.await.expect("release");
                Err(host_errors::host_failed("shutdown failed verbatim"))
            })
            .await
            .expect("host");
            let shutdown = bridge.shutdown();
            tokio::pin!(shutdown);
            tokio::select! {
                result = &mut shutdown => panic!("returned before host: {result:?}"),
                _ = was_cancelled => (),
            }
            release.send(()).expect("release");
            let error = shutdown.await.expect_err("host failure");
            assert_eq!(error.code().wire(), "TEST.HOST_FAILED");
            assert_eq!(error.message(), "shutdown failed verbatim");
            peer.shutdown().await.expect("peer shutdown");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}

#[tokio::test]
async fn panic_after_binding_returns_host_failed_with_the_panic_cause() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let peer = fixture().await;
            let endpoint = peer.endpoint().clone();
            let bridge = Bridge::attach_or_host(
                unavailable.endpoint.clone(),
                move |stop, bound| async move {
                    bound(endpoint);
                    stop.cancelled().await;
                    panic!("controlled host panic")
                },
            )
            .await
            .expect("host");
            let error = bridge.shutdown().await.expect_err("host panicked");
            assert_eq!(error.code().wire(), "DESKTOP.HOST_FAILED");
            assert!(error.message().contains("controlled host panic"), "{error}");
            peer.shutdown().await.expect("peer shutdown");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await;
}

#[cfg(unix)]
#[tokio::test]
async fn final_probe_attaches_when_another_peer_binds() {
    hexide_testing::await_guarded(
        async {
            let unavailable = absent();
            let endpoint = unavailable.endpoint.clone();
            let (sent, received) = oneshot::channel();
            let bridge = Bridge::attach_or_host(endpoint.clone(), move |_, bound| async move {
                let root = tempfile::tempdir().expect("peer root");
                let mut config = config(root.path());
                config.endpoint_flag = Some(endpoint.to_string());
                let peer = DaemonFixture::start_with(
                    Daemon::builder(&app(), &config)
                        .logger(Arc::new(NoopCanonicalLog::named_or_default("desktop-test")))
                        .stores(|| async { Ok(()) })
                        .routes(|()| routes()),
                    || async {},
                )
                .await
                .expect("winning peer");
                assert!(sent.send(peer).is_ok());
                drop(bound);
                Err(host_errors::lock_held("another instance won"))
            })
            .await
            .expect("attach after losing startup");
            bridge.shutdown().await.expect("attached shutdown");
            let peer = received.await.expect("peer");
            assert!(peer.client().get::<Value>("/health").await.is_ok());
            peer.shutdown().await.expect("peer shutdown");
        },
        &"sc-runtime-desktop bridge test",
    )
    .await
}
