//! Monty calls using host functions registered by the application.

use crate::{Script, ScriptEndpoint, ScriptError};
use monty_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, MontyInvoker};
use serde_json::{Value, json};
use tokio::time::Instant;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

/// Runs script endpoints without adding host functions or spawning call tasks.
pub struct MontyRunner {
    invoker: MontyInvoker,
    closed: CancellationToken,
    calls: TaskTracker,
}

impl MontyRunner {
    /// Takes the invoker on which the application registered its host functions.
    pub fn new(invoker: MontyInvoker) -> Self {
        Self {
            invoker,
            closed: CancellationToken::new(),
            calls: TaskTracker::new(),
        }
    }

    /// Reads the source for this call and returns its final JSON expression.
    pub async fn call(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        cancel: CancellationToken,
    ) -> Result<Value, ScriptError> {
        self.calls
            .track_future(async {
                if self.closed.is_cancelled() {
                    return Err(ScriptError::ShutDown);
                }
                self.run(ep, input, cancel).await
            })
            .await
    }

    /// Cancels all calls, waits for them to stop, and refuses subsequent calls.
    pub async fn shutdown(&self) {
        self.closed.cancel();
        self.calls.close();
        self.calls.wait().await;
    }

    async fn run(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        caller: CancellationToken,
    ) -> Result<Value, ScriptError> {
        let Script::Monty(path) = &ep.script else {
            return Err(ScriptError::Script {
                message: "MontyRunner requires a Monty endpoint".into(),
            });
        };
        if caller.is_cancelled() {
            return Err(ScriptError::Cancelled);
        }
        // Keep the existing sub-millisecond endpoint behavior without making
        // it depend on whether the source read wins its timeout race.
        if ep.timeout < std::time::Duration::from_millis(1) {
            return Err(ScriptError::Timeout);
        }
        // The invoker owns the script deadline. Its token inherits shutdown;
        // the caller branch below forwards caller cancellation into it.
        let cancel = self.closed.child_token();
        let _on_drop = cancel.clone().drop_guard();
        let source_path = path.clone();
        let read = tokio::task::spawn_blocking(move || std::fs::read_to_string(source_path));
        let source = tokio::select! {
            biased;
            () = caller.cancelled() => {
                cancel.cancel();
                return Err(ScriptError::Cancelled);
            },
            () = self.closed.cancelled() => return Err(ScriptError::ShutDown),
            result = async {
                match Instant::now().checked_add(ep.timeout) {
                    Some(deadline) => match tokio::time::timeout_at(deadline, read).await {
                        Ok(result) => result,
                        Err(_) => return Err(ScriptError::Timeout),
                    },
                    None => read.await,
                }
                .map_err(|error| error.to_string())
                .and_then(|read| read.map_err(|error| error.to_string()))
                .map_err(|message| ScriptError::Source {
                    path: path.display().to_string(),
                    message,
                })
            } => result?,
        };
        let job = Job {
            kind: self.invoker.kind(),
            spec: json!({"source": source}),
            timeout: ep.timeout,
        };
        let env = Env::new();
        let invocation = self
            .invoker
            .invoke_value(&job, &input, &env, cancel.clone());
        tokio::pin!(invocation);
        let result = tokio::select! {
            biased;
            () = caller.cancelled() => {
                cancel.cancel();
                invocation.await
            },
            result = &mut invocation => result,
        };
        result.map_err(|error| match error.kind {
            ErrorKind::Cancelled if self.closed.is_cancelled() => ScriptError::ShutDown,
            _ => script_error(error),
        })
    }
}

fn script_error(error: InvokeError) -> ScriptError {
    match error.kind {
        ErrorKind::TimedOut => ScriptError::Timeout,
        ErrorKind::Cancelled => ScriptError::Cancelled,
        _ => ScriptError::Script {
            message: error.to_string(),
        },
    }
}
