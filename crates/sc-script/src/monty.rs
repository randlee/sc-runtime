//! Monty calls using host functions registered by the application.

use crate::{Script, ScriptEndpoint, ScriptError};
use monty_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, MontyInvoker};
use serde_json::{Value, json};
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
        let result = self
            .calls
            .track_future(async {
                if self.closed.is_cancelled() {
                    return Err(ScriptError::ShutDown);
                }
                self.run(ep, input, cancel).await
            })
            .await;
        if self.closed.is_cancelled() {
            Err(ScriptError::ShutDown)
        } else {
            result
        }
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
        let cancel = self.closed.child_token();
        let _on_drop = cancel.clone().drop_guard();
        let source_path = path.clone();
        let source = tokio::task::spawn_blocking(move || std::fs::read_to_string(source_path))
            .await
            .map_err(|error| ScriptError::Source {
                path: path.display().to_string(),
                message: error.to_string(),
            })?
            .map_err(|error| ScriptError::Source {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
        let job = self.job(ep, source);
        let env = Env::new();
        let invocation = self
            .invoker
            .invoke_value(&job, &input, &env, cancel.clone());
        tokio::pin!(invocation);
        tokio::select! {
            biased;
            () = caller.cancelled() => {
                cancel.cancel();
                let _ = invocation.await;
                Err(ScriptError::Cancelled)
            }
            result = &mut invocation => result.map_err(script_error),
        }
    }

    fn job(&self, ep: &ScriptEndpoint, source: String) -> Job {
        Job {
            kind: self.invoker.kind(),
            spec: json!({"source": source}),
            timeout: ep.timeout,
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_TIMEOUT;
    use sc_command::OpName;
    use std::time::Duration;

    #[test]
    fn job_preserves_endpoint_timeout_including_the_default() {
        let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
        let endpoint = ScriptEndpoint::new(
            OpName::new("example.script").unwrap(),
            Script::Monty("example.py".into()),
        );
        let job = runner.job(&endpoint, "input".into());
        assert_eq!(job.timeout, DEFAULT_TIMEOUT);
        assert_eq!(job.timeout, Duration::from_secs(10));
        assert_eq!(job.kind.as_str(), "monty");
        assert_eq!(job.spec, json!({"source": "input"}));
        for timeout in [Duration::ZERO, Duration::from_millis(50), Duration::MAX] {
            let endpoint =
                ScriptEndpoint::new(endpoint.name, endpoint.script.clone()).timeout(timeout);
            assert_eq!(runner.job(&endpoint, "input".into()).timeout, timeout);
        }
    }
}
