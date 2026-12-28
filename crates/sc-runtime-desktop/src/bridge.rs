use std::{future::Future, time::Duration};

use sc_command::Envelope;
use sc_error::Error;
use sc_transport::{Client, Endpoint, codes};
use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

// run-omae(a): private rows until the public Desktop catalog lands in .19.
mod compatibility_codes {
    sc_error::error_codes! {
        classes { UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.", }
        HOST_FAILED(detail) wire "DESKTOP.HOST_FAILED" => UNAVAILABLE, Error, "{detail}", "";
        OUTCOME_UNKNOWN wire "DESKTOP.OUTCOME_UNKNOWN" => UNAVAILABLE, Error,
            "the operation may have completed before the request timed out",
            "Verify the operation's result before retrying.";
    }
}

type HostTask = tauri::async_runtime::JoinHandle<Result<(), Error>>;
// Must exceed sc-runtime's 30s drain so cleanup can finish before host abort.
const HOST_LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(45);
// Exceeds sc-runtime's one-second DRAIN_BACKSTOP so its timeout envelope can arrive.
const DAEMON_RESPONSE_MARGIN: Duration = Duration::from_secs(5);

/// Connection to a daemon, optionally owning its shutdown token and task.
pub struct Bridge {
    client: Client,
    endpoint: Endpoint,
    host: Mutex<Option<(CancellationToken, HostTask)>>,
}

impl Bridge {
    /// Attaches to `endpoint`, or runs `host` when its daemon is unavailable.
    /// `host` receives its shutdown token and a callback reporting the bound endpoint.
    ///
    /// # Errors
    /// Returns host errors unchanged, transport failures, or `DESKTOP.HOST_FAILED`.
    pub async fn attach_or_host<H, Fut>(endpoint: Endpoint, host: H) -> Result<Self, Error>
    where
        H: FnOnce(CancellationToken, Box<dyn FnOnce(Endpoint) + Send>) -> Fut,
        Fut: Future<Output = Result<(), Error>> + Send + 'static,
    {
        let client = Client::new(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
        match client.get::<Value>("/health").await {
            Ok(_) => return Ok(Self::attached(client, endpoint)),
            Err(e)
                if matches!(
                    sc_transport::TransportError::of(&e),
                    Some(sc_transport::TransportError::DaemonNotRunning { .. })
                ) => {}
            Err(e) => return Err(transport(&e, &endpoint)),
        }
        let stop = CancellationToken::new();
        let (bound, ready) = oneshot::channel();
        let mut task = tauri::async_runtime::spawn(host(
            stop.clone(),
            Box::new(move |endpoint| {
                let _ = bound.send(endpoint);
            }),
        ));
        match wait_ready(ready, &mut task).await {
            Ok(endpoint) => {
                let client =
                    client_or_stop(daemon_client(endpoint.clone()), &endpoint, &stop, &mut task)
                        .await?;
                Ok(Self {
                    client,
                    endpoint,
                    host: Mutex::new(Some((stop, task))),
                })
            }
            Err(completed) => {
                // Binding lost to another instance: exactly one final probe.
                let reachable = client.get::<Value>("/health").await.is_ok();
                let result = match completed {
                    Some(result) => result,
                    None => joined(&mut task).await,
                };
                if reachable {
                    Ok(Self::attached(client, endpoint))
                } else {
                    result?;
                    Err(host_failed("host stopped before binding".into()))
                }
            }
        }
    }

    /// Posts an operation and returns its JSON envelope unchanged.
    /// Invalid operation names and client failures produce failure envelopes.
    pub async fn call(&self, op: &str, input: Value) -> Value {
        let error = match sc_command::op_path(op) {
            Some(path) => match self.client.post::<Value, _>(&path, &input).await {
                Ok(envelope) => return envelope,
                Err(e) => transport(&e, &self.endpoint),
            },
            None => sc_command::codes::input_invalid("invalid operation name"),
        };
        json!(Envelope::<Value>::from(Err(error)))
    }

    /// Cancels and joins a hosted daemon; attached and stopped bridges do nothing.
    ///
    /// # Errors
    /// Returns host errors unchanged or `DESKTOP.HOST_FAILED`.
    pub async fn shutdown(&self) -> Result<(), Error> {
        // Keep the guard through joining so concurrent callers also wait for release.
        let mut host = self.host.lock().await;
        if let Some((stop, mut task)) = host.take() {
            stop.cancel();
            joined(&mut task).await?;
        }
        Ok(())
    }

    fn attached(client: Client, endpoint: Endpoint) -> Self {
        Self {
            client: client.with_request_timeout(daemon_request_timeout()),
            endpoint,
            host: Mutex::new(None),
        }
    }
}

async fn client_or_stop(
    client: Result<Client, sc_error::Error>,
    endpoint: &Endpoint,
    stop: &CancellationToken,
    task: &mut HostTask,
) -> Result<Client, Error> {
    match client {
        Ok(client) => Ok(client),
        Err(error) => {
            stop.cancel();
            let _ = joined(task).await;
            Err(transport(&error, endpoint))
        }
    }
}

fn daemon_request_timeout() -> Duration {
    sc_transport::HANDLER_TIMEOUT + DAEMON_RESPONSE_MARGIN
}

fn daemon_client(endpoint: Endpoint) -> Result<Client, sc_error::Error> {
    Ok(Client::new(endpoint)?.with_request_timeout(daemon_request_timeout()))
}

async fn wait_ready(
    ready: oneshot::Receiver<Endpoint>,
    task: &mut HostTask,
) -> Result<Endpoint, Option<Result<(), Error>>> {
    tokio::select! {
        biased;
        result = ready => result.map_err(|_| None),
        result = &mut *task => Err(Some(host_result(result))),
    }
}

fn host_result(result: tauri::Result<Result<(), Error>>) -> Result<(), Error> {
    result.map_err(|error| host_failed(error.to_string()))?
}

fn transport(error: &Error, endpoint: &Endpoint) -> Error {
    let cause = sc_transport::cause_text(error);
    let projected = if error.code() == codes::TIMED_OUT {
        compatibility_codes::outcome_unknown().with_source(error.clone())
    } else {
        error.clone()
    };
    projected
        .with_field("endpoint", endpoint.to_string())
        .with_field("cause", cause)
}

fn host_failed(message: String) -> Error {
    compatibility_codes::host_failed(message)
}

async fn joined(task: &mut HostTask) -> Result<(), Error> {
    match tokio::time::timeout(HOST_LIFECYCLE_TIMEOUT, &mut *task).await {
        Err(_) => {
            task.abort();
            let _ = (&mut *task).await;
            Err(host_failed("host did not stop before deadline".into()))
        }
        Ok(result) => host_result(result),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAEMON_DRAIN_WINDOW: Duration = Duration::from_secs(30);

    struct DropSignal(Option<oneshot::Sender<()>>);

    impl Drop for DropSignal {
        fn drop(&mut self) {
            if let Some(signal) = self.0.take() {
                let _ = signal.send(());
            }
        }
    }

    #[tokio::test]
    async fn client_failure_cancels_and_joins_the_host() {
        let stop = CancellationToken::new();
        let worker_stop = stop.clone();
        let (finished, finished_rx) = oneshot::channel();
        let mut task = HostTask::Tokio(tokio::spawn(async move {
            worker_stop.cancelled().await;
            finished.send(()).expect("report completion");
            Ok(())
        }));
        let error = "invalid".parse::<Endpoint>().expect_err("invalid endpoint");
        let endpoint = Endpoint::Tcp("127.0.0.1:1".parse().expect("endpoint"));
        let result = client_or_stop(Err(error), &endpoint, &stop, &mut task).await;
        assert_eq!(
            result.expect_err("client error").code().wire(),
            "TRANSPORT.INVALID_ENDPOINT"
        );
        assert!(stop.is_cancelled());
        hexide_testing::await_guarded(
            async { finished_rx.await.expect("host completed before return") },
            &"desktop bridge unit test host completion",
        )
        .await;
    }

    #[tokio::test]
    async fn daemon_request_timeout_envelope_reaches_the_bridge_unchanged() {
        use axum::{
            Json, Router,
            routing::{get, post},
        };
        // Controlled HTTP response body; this test checks lossless forwarding.
        let envelope = json!({
            "version": "1", "ok": false, "data": null,
            "error": {
                "schema": "sc-error/1", "code": "RUNTIME.REQUEST_TIMEOUT",
                "class": "UNAVAILABLE", "severity": "error",
                "message": "the handler exceeded its time limit", "details": {},
                "hints": ["completion may be unknown; reconcile the operation outcome before considering a replay"],
                "cause": []
            }
        });
        let expected = envelope.clone();
        let router = Router::new()
            .route("/health", get(|| async { Json(json!({"status": "ok"})) }))
            .route(
                "/ops/widget.slow",
                post(move || async move {
                    (axum::http::StatusCode::SERVICE_UNAVAILABLE, Json(envelope))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let endpoint = Endpoint::Tcp(listener.local_addr().expect("address"));
        let stop = CancellationToken::new();
        let server_stop = stop.clone();
        let server = tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(server_stop.cancelled_owned())
                .await
                .expect("serve");
        });
        let bridge = Bridge::attach_or_host(endpoint, |_, _| async { unreachable!() })
            .await
            .expect("attach");
        let result = bridge.call("widget.slow", json!({})).await;
        assert_eq!(result["error"]["code"], "RUNTIME.REQUEST_TIMEOUT");
        assert_eq!(result, expected);
        bridge.shutdown().await.expect("attached shutdown");
        stop.cancel();
        hexide_testing::await_guarded(
            async { server.await.expect("server stopped") },
            &"desktop bridge unit test server shutdown",
        )
        .await;
    }

    #[test]
    fn desktop_request_timeout_exceeds_handler_deadline() {
        assert!(daemon_request_timeout() > sc_transport::HANDLER_TIMEOUT);
    }

    #[tokio::test]
    async fn host_exit_is_observed_while_the_bound_callback_is_retained() {
        let (bound, ready) = oneshot::channel();
        let (sender, captured) = oneshot::channel();
        let mut task = HostTask::Tokio(tokio::spawn(async move {
            sender.send(bound).expect("transfer bound sender");
            Ok(())
        }));
        let _held_bound = hexide_testing::await_guarded(
            async { captured.await.expect("retain bound sender") },
            &"desktop bridge unit test retain bound sender",
        )
        .await;
        match wait_ready(ready, &mut task).await {
            Err(Some(Ok(()))) => (),
            other => panic!("expected completed host, got {other:?}"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_deadline_aborts_a_host_that_ignores_cancel() {
        let (started, started_rx) = oneshot::channel();
        let (dropped, dropped_rx) = oneshot::channel();
        // Keep the host and its deadline on this one paused runtime.
        let mut task = HostTask::Tokio(tokio::spawn(async move {
            let _signal = DropSignal(Some(dropped));
            let _ = started.send(());
            std::future::pending::<Result<(), Error>>().await
        }));
        started_rx.await.expect("host task started");
        let error = joined(&mut task).await.expect_err("shutdown deadline");
        assert_eq!(error.code().wire(), "DESKTOP.HOST_FAILED");
        dropped_rx
            .await
            .expect("aborted host was dropped before return");
    }

    #[test]
    fn transport_decode_failure_preserves_http_status_and_preview() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().unwrap());
        let error = codes::response_decode(502, "bad gateway")
            .with_source(std::io::Error::other("invalid JSON"));
        let wire: Value = serde_json::from_str(&transport(&error, &endpoint).to_json()).unwrap();
        assert_eq!(
            wire["details"]["cause"],
            "http 502: invalid JSON: bad gateway"
        );
        assert_eq!(wire["details"]["status"], 502);
    }

    // ADR-RUN-0006: a forwarded shared error retains all occurrence data.
    #[test]
    fn other_transport_errors_keep_data_source_and_desktop_context() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().expect("address"));
        let original = codes::request(endpoint.to_string())
            .with_field("attempt", sc_error::Field::UInt(1))
            .with_source(std::io::Error::other("original request cause"));
        let expected = original
            .clone()
            .with_field("endpoint", endpoint.to_string())
            .with_field("cause", "original request cause");
        assert_eq!(
            transport(&original, &endpoint).to_json(),
            expected.to_json()
        );
    }

    #[test]
    fn transport_timeouts_report_unknown_outcome_and_verify_before_retry() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().expect("address"));
        let timed_out = codes::timed_out(endpoint.to_string())
            .with_source(std::io::Error::other("request deadline elapsed"));
        let error = transport(&timed_out, &endpoint);
        assert_eq!(error.class(), compatibility_codes::UNAVAILABLE);
        assert_eq!(error.code().wire(), "DESKTOP.OUTCOME_UNKNOWN");
        assert_eq!(
            error.fields().hints,
            ["Verify the operation's result before retrying."]
        );
        let wire: Value = serde_json::from_str(&error.to_json()).expect("shared error document");
        assert_eq!(wire["details"]["endpoint"], endpoint.to_string());
        assert_eq!(wire["details"]["cause"], "request deadline elapsed");
        let source = std::error::Error::source(&error).expect("transport source");
        assert_eq!(
            source
                .downcast_ref::<Error>()
                .expect("shared source")
                .to_json(),
            timed_out.to_json()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn full_daemon_drain_finishes_before_host_stop_deadline() {
        let (started, started_rx) = oneshot::channel();
        let (drain_complete, drain_complete_rx) = oneshot::channel();
        let (cleanup_started, cleanup_started_rx) = oneshot::channel();
        let (cleanup, cleanup_rx) = oneshot::channel();
        // Keep the host and its deadline on this one paused runtime.
        let mut task = HostTask::Tokio(tokio::spawn(async move {
            let _ = started.send(());
            drain_complete_rx.await.expect("drain completion");
            let _ = cleanup_started.send(());
            cleanup_rx.await.expect("cleanup release");
            Ok(())
        }));
        started_rx.await.expect("host started draining");
        let (joining, joining_rx) = oneshot::channel();
        let join = tokio::spawn(async move {
            let _ = joining.send(());
            joined(&mut task).await
        });
        joining_rx.await.expect("stop deadline started");

        tokio::time::advance(DAEMON_DRAIN_WINDOW).await;
        drain_complete.send(()).expect("complete full drain");
        cleanup_started_rx.await.expect("cleanup started");
        tokio::time::advance(Duration::from_secs(1)).await;
        cleanup.send(()).expect("release cleanup");

        join.await
            .expect("join task")
            .expect("cleanup finishes before the 45s stop deadline");
    }
}
