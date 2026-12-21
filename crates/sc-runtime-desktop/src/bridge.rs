use std::{error::Error, future::Future};

use sc_command::{Envelope, ErrorKind, OpError};
use sc_transport::{Client, Endpoint, TransportError};
use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;

type HostTask = tauri::async_runtime::JoinHandle<Result<(), String>>;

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
        let client = Client::new(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
        match client.get::<Value>("/health").await {
            Ok(_) => {
                return Ok(Self {
                    client,
                    endpoint,
                    host: Mutex::new(None),
                });
            }
            Err(e) if e.code() == "DAEMON.NOT_RUNNING" => (),
            Err(e) => return Err(transport(&e, &endpoint)),
        }
        let stop = CancellationToken::new();
        let (bound, ready) = oneshot::channel();
        let task = tauri::async_runtime::spawn(host(
            stop.clone(),
            Box::new(move |endpoint| {
                let _ = bound.send(endpoint);
            }),
        ));
        match ready.await {
            Ok(endpoint) => {
                let client = Client::new(endpoint.clone()).map_err(|e| transport(&e, &endpoint))?;
                Ok(Self {
                    client,
                    endpoint,
                    host: Mutex::new(Some((stop, task))),
                })
            }
            Err(_) => {
                // Binding lost to another instance: exactly one final probe.
                let reachable = client.get::<Value>("/health").await.is_ok();
                let result = joined(task.await);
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
                Err(e) if e.code() == "DAEMON.NOT_RUNNING" => transport(&e, &self.endpoint),
                Err(e) => OpError::from_code(ErrorKind::Internal, "DESKTOP.CLIENT", e.to_string()),
            },
            None => OpError::from_code(
                ErrorKind::InvalidInput,
                "INPUT.INVALID",
                "invalid operation name",
            ),
        };
        serde_json::to_value(Envelope::<Value>::failure(error)).unwrap_or_else(|error| {
            json!({"version": sc_command::ENVELOPE_VERSION, "ok": false, "data": null,
                "error": {"kind": "internal", "code": "DESKTOP.CLIENT", "message": error.to_string()}})
        })
    }

    /// Cancels and joins a hosted daemon; attached and stopped bridges do nothing.
    ///
    /// # Errors
    /// Returns `DESKTOP.HOST_FAILED` with the host's error, or `DESKTOP.HOST_PANICKED`.
    pub async fn shutdown(&self) -> Result<(), OpError> {
        // Keep the guard through joining so concurrent callers also wait for release.
        let mut host = self.host.lock().await;
        if let Some((stop, task)) = host.take() {
            stop.cancel();
            joined(task.await)?;
        }
        Ok(())
    }
}

fn transport(error: &TransportError, endpoint: &Endpoint) -> OpError {
    OpError::from_transport_strings(
        error.code(),
        &endpoint.to_string(),
        &error
            .source()
            .map_or_else(|| error.to_string(), ToString::to_string),
        None,
    )
}

fn host_failed(message: String) -> OpError {
    OpError::from_code(ErrorKind::Unavailable, "DESKTOP.HOST_FAILED", message)
}

fn joined(result: tauri::Result<Result<(), String>>) -> Result<(), OpError> {
    match result {
        Ok(result) => result.map_err(host_failed),
        Err(error) => Err(OpError::from_code(
            ErrorKind::Internal,
            "DESKTOP.HOST_PANICKED",
            error.to_string(),
        )),
    }
}
