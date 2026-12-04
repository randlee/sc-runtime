//! Real UDS/TCP requests with test-owned handler gates. No elapsed-time assertions.
#![cfg(test)]
use super::*;
use axum::{
    Json,
    extract::Path,
    routing::{get, post},
};
use sc_transport::Endpoint;
use tokio::{
    sync::{mpsc, watch},
    task::JoinSet,
};

struct Serving {
    endpoints: Vec<Endpoint>,
    stop: Option<oneshot::Sender<()>>,
    task: JoinSet<Result<(), RuntimeError>>,
}
impl Serving {
    async fn start(
        config: DaemonConfig,
        routes: OpenApiRouter,
        drain_test: crate::router::DrainTestControl,
    ) -> Self {
        let (bound, ready) = oneshot::channel();
        let (stop, stopped) = oneshot::channel();
        let mut control = RunControl::detached(Some(stopped));
        control.drain_test = Some(drain_test);
        let mut task = JoinSet::new();
        task.spawn(async move {
            Daemon::builder(&app(), &config)
                .stores(|| async { Ok(()) })
                .routes(move |()| routes)
                .with_control(control)
                .run_with_cleanup_and_bound(
                    move |endpoints| {
                        let _ = bound.send(endpoints.to_vec());
                    },
                    || async {},
                )
                .await
        });
        Self {
            endpoints: ready.await.expect("listeners bound"),
            stop: Some(stop),
            task,
        }
    }
    fn stop(&mut self) {
        self.stop
            .take()
            .expect("shutdown once")
            .send(())
            .expect("stop daemon");
    }
    async fn finish(mut self) {
        self.task
            .join_next()
            .await
            .expect("daemon task")
            .expect("daemon joined")
            .expect("graceful shutdown");
    }
}
fn dual_config(root: &std::path::Path) -> DaemonConfig {
    let mut config = rooted_config(root);
    #[cfg(unix)]
    {
        config.endpoint_flags = vec![
            format!("uds:{}", root.join("limits.sock").display()),
            "tcp:127.0.0.1:0".into(),
        ];
    }
    #[cfg(windows)]
    {
        config.endpoint_flags = vec!["tcp:127.0.0.1:0".into(), "tcp:127.0.0.2:0".into()];
    }
    config
}
fn request(endpoint: &Endpoint, path: &str, method: reqwest::Method) -> reqwest::RequestBuilder {
    let client = reqwest::Client::builder()
        .connect_timeout(crate::constants::HANG_GUARD)
        .timeout(crate::constants::HANG_GUARD);
    let (client, url) = match endpoint {
        Endpoint::Tcp(address) => (client, format!("http://{address}{path}")),
        #[cfg(unix)]
        Endpoint::Uds(socket) => (
            client.unix_socket(socket.clone()),
            format!("http://localhost{path}"),
        ),
        other => panic!("unsupported test endpoint: {other}"),
    };
    client.build().expect("client").request(method, url)
}
struct HeldRoutes {
    router: OpenApiRouter,
    entered: mpsc::UnboundedReceiver<usize>,
    _release: watch::Sender<bool>,
    cancelled: [Arc<AtomicBool>; 2],
}
fn held_routes() -> HeldRoutes {
    let (entered, receiver) = mpsc::unbounded_channel();
    let (release, released) = watch::channel(false);
    let cancelled = [
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    ];
    let flags = cancelled.clone();
    let router = OpenApiRouter::new()
        .route(
            "/hold/{index}",
            get(move |Path(index): Path<usize>| {
                let entered = entered.clone();
                let mut released = released.clone();
                let flag = flags[index].clone();
                async move {
                    let _cancelled = CancelOnDrop(flag);
                    entered.send(index).expect("handler receipt");
                    released
                        .wait_for(|ready| *ready)
                        .await
                        .expect("test retains handler gate");
                    "released"
                }
            }),
        )
        .route(
            "/body",
            post(|Json(value): Json<serde_json::Value>| async move { Json(value) }),
        );
    HeldRoutes {
        router,
        entered: receiver,
        _release: release,
        cancelled,
    }
}
type Response = (usize, reqwest::StatusCode, serde_json::Value);
fn blocked_requests(endpoints: &[Endpoint]) -> JoinSet<Response> {
    assert_eq!(endpoints.len(), 2);
    let mut requests = JoinSet::new();
    for (index, endpoint) in endpoints.iter().enumerate() {
        let request = request(endpoint, &format!("/hold/{index}"), reqwest::Method::GET);
        requests.spawn(async move {
            let response = request.send().await.expect("blocked request response");
            let status = response.status();
            let body = response.json().await.expect("timeout envelope");
            (index, status, body)
        });
    }
    requests
}
fn assert_timeout(response: Response, code: &str) {
    assert_eq!(response.1, reqwest::StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.2["ok"], false);
    assert_eq!(response.2["error"]["code"], code);
}

#[tokio::test]
async fn drain_spans_both_listeners() {
    tokio::time::timeout(crate::constants::HANG_GUARD, async {
        let root=tempfile::tempdir().expect("instance root");
        let mut config=dual_config(root.path());
        // The explicit expiry input drives this zero-budget drain.
        config.limits.drain_timeout=std::time::Duration::ZERO;
        // Only shutdown can expire these handlers before the failure-only guard.
        config.limits.request_timeout=crate::constants::HANG_GUARD.saturating_mul(2);
        let HeldRoutes {router,mut entered,_release,cancelled}=held_routes();
        let drain_entered = Arc::new(tokio::sync::Notify::new());
        let (expire, expired) = watch::channel(false);
        let control = crate::router::DrainTestControl { entered: Arc::clone(&drain_entered), expired };
        let mut server = Serving::start(config,router,control).await;
        let mut requests=blocked_requests(&server.endpoints);
        let mut started=std::collections::BTreeSet::new();
        while started.len()<2 {
            tokio::select! {
                receipt=entered.recv()=>{ started.insert(receipt.expect("handler entered")); }
                completed=requests.join_next()=>panic!("request ended before shutdown and gate release: {completed:?}"),
            }
        }
        // Register both receipts before shutdown: Notify stores only one permit
        // when there are no waiters, so two late registrations could lose one.
        let mut first = Box::pin(drain_entered.notified());
        let mut second = Box::pin(drain_entered.notified());
        first.as_mut().enable();
        second.as_mut().enable();
        server.stop();
        first.await;
        second.await;
        expire.send(true).expect("expire both drains");
        let mut seen=std::collections::BTreeSet::new();
        while let Some(response)=requests.join_next().await {
            let response=response.expect("request task");seen.insert(response.0);
            assert_timeout(response,crate::constants::CODE_DRAIN_TIMEOUT);
        }
        assert_eq!(seen,started);
        assert!(cancelled.iter().all(|flag| flag.load(Ordering::SeqCst)));
        server.finish().await;
    }).await.expect("dual listener drain hang guard");
}

#[tokio::test]
async fn limits_from_config_applied() {
    tokio::time::timeout(crate::constants::HANG_GUARD, async {
        let root = tempfile::tempdir().expect("body limit root");
        let mut config = dual_config(root.path());
        config.limits.body_limit_bytes = 24;
        config.limits.request_timeout = crate::constants::HANG_GUARD;
        let routes = held_routes();
        let (_expire, expired) = watch::channel(true);
        let control = crate::router::DrainTestControl {
            entered: Arc::new(tokio::sync::Notify::new()),
            expired,
        };
        let mut server = Serving::start(config, routes.router, control).await;
        for endpoint in &server.endpoints {
            let response = request(endpoint, "/body", reqwest::Method::POST)
                .json(&serde_json::json!({"payload":"larger than the configured body limit"}))
                .send()
                .await
                .expect("oversized JSON response");
            assert_eq!(response.status(), reqwest::StatusCode::PAYLOAD_TOO_LARGE);
        }
        server.stop();
        server.finish().await;

        // Exact request-budget forwarding is checked without real I/O by
        // builder::tests::configured_drain_timeout_adds_the_existing_backstop;
        // router tests drive request expiry with a paused clock.
    })
    .await
    .expect("configured limits hang guard");
}
