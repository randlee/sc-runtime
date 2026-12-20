use std::{future::Future, time::Duration};

use sc_command::{CODE_INPUT_INVALID, Envelope, ErrorKind, OpError};
use sc_transport::{CODE_DAEMON_NOT_RUNNING, Client, Endpoint, TransportError};
use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

type HostTask = tauri::async_runtime::JoinHandle<Result<(), String>>;
const HOST_LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(30);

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
    /// Returns transport failures, `DESKTOP.HOST_FAILED`, or `DESKTOP.HOST_PANICKED`.
    pub async fn attach_or_host<H, Fut>(endpoint: Endpoint, host: H) -> Result<Self, OpError>
    where
        H: FnOnce(CancellationToken, Box<dyn FnOnce(Endpoint) + Send>) -> Fut,
        Fut: Future<Output = Result<(), String>> + Send + 'static,
    {
        let client = daemon_client(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
        match client.get::<Value>("/health").await {
            Ok(_) => return Ok(Self::new(client, endpoint, None)),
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
        match wait_ready(ready, &mut task, HOST_LIFECYCLE_TIMEOUT).await {
            Ok(endpoint) => {
                let client =
                    daemon_client(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
                Ok(Self::new(client, endpoint, Some((stop, task))))
            }
            Err(Some(error)) => {
                if client.get::<Value>("/health").await.is_ok() {
                    Ok(Self::new(client, endpoint, None))
                } else {
                    Err(error)
                }
            }
            Err(None) => {
                // Binding lost to another instance: exactly one final probe.
                let reachable = client.get::<Value>("/health").await.is_ok();
                let result = joined(&mut task, HOST_LIFECYCLE_TIMEOUT).await;
                if reachable {
                    Ok(Self::new(client, endpoint, None))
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
                Err(e) if e.code() == CODE_DAEMON_NOT_RUNNING => transport(&e, &self.endpoint),
                Err(e) => OpError::from_code(ErrorKind::Internal, "DESKTOP.CLIENT", e.to_string()),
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
    /// Returns `DESKTOP.HOST_FAILED` with the host's error, or `DESKTOP.HOST_PANICKED`.
    pub async fn shutdown(&self) -> Result<(), OpError> {
        // Keep the guard through joining so concurrent callers also wait for release.
        let mut host = self.host.lock().await;
        if let Some((stop, mut task)) = host.take() {
            stop.cancel();
            joined(&mut task, HOST_LIFECYCLE_TIMEOUT).await?;
        }
        Ok(())
    }

    fn new(
        client: Client,
        endpoint: Endpoint,
        host: Option<(CancellationToken, HostTask)>,
    ) -> Self {
        Self {
            client,
            endpoint,
            host: Mutex::new(host),
        }
    }
}

fn daemon_client(endpoint: Endpoint) -> Result<Client, TransportError> {
    Ok(Client::new(endpoint)?.with_request_timeout(daemon_request_timeout()))
}

fn daemon_request_timeout() -> Duration {
    sc_runtime::HANDLER_TIMEOUT
}

async fn wait_ready(
    ready: oneshot::Receiver<Endpoint>,
    task: &mut HostTask,
    timeout: Duration,
) -> Result<Endpoint, Option<OpError>> {
    match tokio::time::timeout(timeout, ready).await {
        Ok(Ok(endpoint)) => Ok(endpoint),
        Ok(Err(_)) => Err(None),
        Err(_) => {
            task.abort();
            Err(Some(host_failed(
                "host did not bind before deadline".into(),
            )))
        }
    }
}

fn transport(error: &TransportError, endpoint: &Endpoint) -> OpError {
    OpError::from_transport_strings(error.code(), &endpoint.to_string(), &error.detail(), None)
}

fn host_failed(message: String) -> OpError {
    OpError::from_code(ErrorKind::Unavailable, "DESKTOP.HOST_FAILED", message)
}

async fn joined(task: &mut HostTask, timeout: Duration) -> Result<(), OpError> {
    match tokio::time::timeout(timeout, &mut *task).await {
        Err(_) => {
            task.abort();
            Err(host_failed("host did not stop before deadline".into()))
        }
        Ok(result) => match result {
            Ok(result) => result.map_err(host_failed),
            Err(error) => Err(OpError::from_code(
                ErrorKind::Internal,
                "DESKTOP.HOST_PANICKED",
                error.to_string(),
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_uses_the_canonical_handler_deadline() {
        assert_eq!(daemon_request_timeout(), sc_runtime::HANDLER_TIMEOUT);
    }

    #[tokio::test]
    async fn binding_deadline_aborts_a_host_that_never_binds() {
        let (_bound, ready) = oneshot::channel();
        let mut task = tauri::async_runtime::spawn(std::future::pending::<Result<(), String>>());
        let error = wait_ready(ready, &mut task, Duration::ZERO)
            .await
            .expect_err("binding deadline")
            .expect("deadline error");
        assert_eq!(error.code.as_str(), "DESKTOP.HOST_FAILED");
        assert!(matches!(
            task.await.expect_err("host was aborted"),
            tauri::Error::JoinError(error) if error.is_cancelled()
        ));
    }

    #[tokio::test]
    async fn shutdown_deadline_aborts_a_host_that_ignores_cancel() {
        let mut task = tauri::async_runtime::spawn(std::future::pending::<Result<(), String>>());
        let error = joined(&mut task, Duration::ZERO)
            .await
            .expect_err("shutdown deadline");
        assert_eq!(error.code.as_str(), "DESKTOP.HOST_FAILED");
        assert!(matches!(
            task.await.expect_err("host was aborted"),
            tauri::Error::JoinError(error) if error.is_cancelled()
        ));
    }
}
