//! Monty calls using host functions registered by the application.

use crate::{Script, ScriptEndpoint, ScriptError};
use monty_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, MontyInvoker};
use serde_json::{Value, json};
use std::time::Duration;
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
        // The endpoint timeout bounds the source read and the script. Below
        // monty-invoke's 1 ms floor is a timeout; above its 24 h cap is clamped.
        if ep.timeout < Duration::from_millis(1) {
            return Err(ScriptError::Timeout);
        }
        let deadline = Instant::now() + ep.timeout.min(MAX_JOB_TIMEOUT);
        let cancel = self.closed.child_token();
        let _on_drop = cancel.clone().drop_guard();
        let work = async {
            let source_path = path.clone();
            let source = tokio::task::spawn_blocking(move || std::fs::read_to_string(source_path))
                .await
                .map_err(|error| error.to_string())
                .and_then(|read| read.map_err(|error| error.to_string()))
                .map_err(|message| ScriptError::Source {
                    path: path.display().to_string(),
                    message,
                })?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ScriptError::Timeout);
            }
            let job = Job {
                kind: self.invoker.kind(),
                spec: json!({"source": source}),
                timeout: remaining,
            };
            self.invoker
                .invoke_value(&job, &input, &Env::new(), cancel.clone())
                .await
                .map_err(|error| match error.kind {
                    // Interrupted by shutdown; completed results are never rewritten.
                    ErrorKind::Cancelled if self.closed.is_cancelled() => ScriptError::ShutDown,
                    _ => script_error(error),
                })
        };
        tokio::pin!(work);
        let bounded = tokio::time::timeout_at(deadline, &mut work);
        let outcome = tokio::select! {
            biased;
            () = caller.cancelled() => Err(ScriptError::Cancelled),
            finished = bounded => match finished {
                Ok(result) => return result,
                Err(_) => Err(ScriptError::Timeout),
            },
        };
        // Stop the script before reporting cancellation or timeout.
        cancel.cancel();
        let _ = work.await;
        outcome
    }
}

/// monty-invoke's largest accepted job timeout.
const MAX_JOB_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

fn script_error(error: InvokeError) -> ScriptError {
    match error.kind {
        ErrorKind::TimedOut => ScriptError::Timeout,
        ErrorKind::Cancelled => ScriptError::Cancelled,
        _ => ScriptError::Script {
            message: error.to_string(),
        },
    }
}
