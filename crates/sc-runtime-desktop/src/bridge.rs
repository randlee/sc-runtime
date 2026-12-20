use std::{future::Future, time::Duration};

use sc_command::{CODE_INPUT_INVALID, Envelope, ErrorKind, OpError};
use sc_transport::{CODE_DAEMON_NOT_RUNNING, CODE_TIMED_OUT, Client, Endpoint, TransportError};
use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

type HostTask = tauri::async_runtime::JoinHandle<Result<(), OpError>>;
// Must exceed sc-runtime's 30s drain so cleanup can finish before host abort.
const HOST_LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(45);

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
    pub async fn attach_or_host<H, Fut>(endpoint: Endpoint, host: H) -> Result<Self, OpError>
    where
        H: FnOnce(CancellationToken, Box<dyn FnOnce(Endpoint) + Send>) -> Fut,
        Fut: Future<Output = Result<(), OpError>> + Send + 'static,
    {
        let client = daemon_client(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
        match client.get::<Value>("/health").await {
            Ok(_) => {
                return Ok(Self {
                    client,
                    endpoint,
                    host: Mutex::new(None),
                });
            }
            Err(e) if e.code() == CODE_DAEMON_NOT_RUNNING => (),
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
        match wait_ready(ready, &mut task, &stop, HOST_LIFECYCLE_TIMEOUT).await {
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
            Err(Some(error)) => Err(error),
            Err(None) => {
                // Binding lost to another instance: exactly one final probe.
                let reachable = client.get::<Value>("/health").await.is_ok();
                let result = joined(&mut task).await;
                if reachable {
                    Ok(Self {
                        client,
                        endpoint,
                        host: Mutex::new(None),
                    })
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
            None => OpError::from_code(
                ErrorKind::InvalidInput,
                CODE_INPUT_INVALID,
                "invalid operation name",
            ),
        };
        json!(Envelope::<Value>::failure(error))
    }

    /// Cancels and joins a hosted daemon; attached and stopped bridges do nothing.
    ///
    /// # Errors
    /// Returns host errors unchanged or `DESKTOP.HOST_FAILED`.
    pub async fn shutdown(&self) -> Result<(), OpError> {
        // Keep the guard through joining so concurrent callers also wait for release.
        let mut host = self.host.lock().await;
        if let Some((stop, mut task)) = host.take() {
            stop.cancel();
            joined(&mut task).await?;
        }
        Ok(())
    }
}

async fn client_or_stop(
    client: Result<Client, TransportError>,
    endpoint: &Endpoint,
    stop: &CancellationToken,
    task: &mut HostTask,
) -> Result<Client, OpError> {
    match client {
        Ok(client) => Ok(client),
        Err(error) => {
            stop.cancel();
            let _ = joined(task).await;
            Err(transport(&error, endpoint))
        }
    }
}

fn daemon_client(endpoint: Endpoint) -> Result<Client, TransportError> {
    Ok(Client::new(endpoint)?.with_request_timeout(DAEMON_HANDLER_TIMEOUT))
}

// Keep aligned with the runtime's 30-second handler deadline.
const DAEMON_HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

async fn wait_ready(
    ready: oneshot::Receiver<Endpoint>,
    task: &mut HostTask,
    stop: &CancellationToken,
    timeout: Duration,
) -> Result<Endpoint, Option<OpError>> {
    match tokio::time::timeout(timeout, ready).await {
        Ok(Ok(endpoint)) => Ok(endpoint),
        Ok(Err(_)) => Err(None),
        Err(_) => {
            stop.cancel();
            task.abort();
            let _ = (&mut *task).await;
            Err(Some(host_failed(
                "host did not bind before deadline".into(),
            )))
        }
    }
}

fn transport(error: &TransportError, endpoint: &Endpoint) -> OpError {
    transport_parts(error.code(), endpoint, &error.detail())
}

fn transport_parts(code: &str, endpoint: &Endpoint, cause: &str) -> OpError {
    let endpoint = endpoint.to_string();
    if code == CODE_TIMED_OUT {
        OpError::from_code(
            ErrorKind::Unavailable,
            "DESKTOP.OUTCOME_UNKNOWN",
            "the operation may have completed before the request timed out",
        )
        .with_details(json!({"endpoint": endpoint, "cause": cause}))
        .with_suggestion("Verify the operation's result before retrying.")
    } else {
        OpError::from_transport_strings(code, &endpoint, cause, None)
    }
}

fn host_failed(message: String) -> OpError {
    OpError::from_code(ErrorKind::Unavailable, "DESKTOP.HOST_FAILED", message)
}

async fn joined(task: &mut HostTask) -> Result<(), OpError> {
    match tokio::time::timeout(HOST_LIFECYCLE_TIMEOUT, &mut *task).await {
        Err(_) => {
            task.abort();
            let _ = (&mut *task).await;
            Err(host_failed("host did not stop before deadline".into()))
        }
        Ok(Ok(result)) => result,
        Ok(Err(error)) => Err(host_failed(error.to_string())),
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
            result.err().expect("client error").code.as_str(),
            "TRANSPORT.INVALID_ENDPOINT"
        );
        assert!(stop.is_cancelled());
        finished_rx.await.expect("host completed before return");
    }

    #[test]
    fn client_uses_the_canonical_handler_deadline() {
        assert_eq!(DAEMON_HANDLER_TIMEOUT, Duration::from_secs(30));
    }

    #[tokio::test]
    async fn binding_deadline_aborts_a_host_that_never_binds() {
        let (_bound, ready) = oneshot::channel();
        let (started, started_rx) = oneshot::channel();
        let (dropped, dropped_rx) = oneshot::channel();
        let mut task = tauri::async_runtime::spawn(async move {
            let _signal = DropSignal(Some(dropped));
            let _ = started.send(());
            std::future::pending::<Result<(), OpError>>().await
        });
        started_rx.await.expect("host task started");
        let stop = CancellationToken::new();
        let error = wait_ready(ready, &mut task, &stop, Duration::ZERO)
            .await
            .expect_err("binding deadline")
            .expect("deadline error");
        assert_eq!(error.code.as_str(), "DESKTOP.HOST_FAILED");
        assert!(stop.is_cancelled());
        dropped_rx
            .await
            .expect("aborted host was dropped before return");
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_deadline_aborts_a_host_that_ignores_cancel() {
        let (started, started_rx) = oneshot::channel();
        let (dropped, dropped_rx) = oneshot::channel();
        // Keep the host and its deadline on this one paused runtime.
        let mut task = HostTask::Tokio(tokio::spawn(async move {
            let _signal = DropSignal(Some(dropped));
            let _ = started.send(());
            std::future::pending::<Result<(), OpError>>().await
        }));
        started_rx.await.expect("host task started");
        let error = joined(&mut task).await.expect_err("shutdown deadline");
        assert_eq!(error.code.as_str(), "DESKTOP.HOST_FAILED");
        dropped_rx
            .await
            .expect("aborted host was dropped before return");
    }

    #[test]
    fn transport_timeouts_report_unknown_outcome_and_verify_before_retry() {
        let endpoint = Endpoint::Tcp("127.0.0.1:9".parse().expect("address"));
        let error = transport_parts(CODE_TIMED_OUT, &endpoint, "request deadline elapsed");
        assert_eq!(error.kind, ErrorKind::Unavailable);
        assert_eq!(error.code.as_str(), "DESKTOP.OUTCOME_UNKNOWN");
        assert_eq!(
            error.suggested_action(),
            Some("Verify the operation's result before retrying.")
        );
        assert_eq!(
            error.details.as_deref().unwrap()["endpoint"],
            endpoint.to_string()
        );
        assert_eq!(
            error.details.as_deref().unwrap()["cause"],
            "request deadline elapsed"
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
