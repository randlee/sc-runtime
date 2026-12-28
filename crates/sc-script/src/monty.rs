//! Monty calls using host functions registered by the application.

use crate::{Script, ScriptEndpoint, error};
use monty_invoke::{Env, Invoker, Job, MontyInvoker};
use serde_json::{Value, json};
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

const MAX_JOB_TIMEOUT: Duration = Duration::from_secs(86_400);
const MIN_JOB_TIMEOUT: Duration = Duration::from_millis(1);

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
    ) -> Result<Value, sc_error::Error> {
        self.calls
            .track_future(async {
                if self.closed.is_cancelled() {
                    return Err(error::shut_down());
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
    ) -> Result<Value, sc_error::Error> {
        let Script::Monty(path) = &ep.script else {
            return Err(
                error::invalid_input().with_message("MontyRunner requires a Monty endpoint")
            );
        };
        let source_path = path.clone();
        let source_display = path.display().to_string();
        let source_read = async move {
            tokio::task::spawn_blocking(move || std::fs::read_to_string(source_path))
                .await
                .map_err(source_worker_error)?
                .map_err(|err| error::source(source_display, &err).with_source(err))
        };
        self.run_with_source(ep, input, caller, source_read).await
    }

    async fn run_with_source<F>(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        caller: CancellationToken,
        source_read: F,
    ) -> Result<Value, sc_error::Error>
    where
        F: Future<Output = Result<String, sc_error::Error>> + Send,
    {
        if caller.is_cancelled() {
            return Err(monty_cancelled());
        }
        // Preserve sub-millisecond endpoint behavior before source reading.
        if ep.timeout < MIN_JOB_TIMEOUT {
            return Err(monty_timed_out());
        }
        let timeout = ep.timeout.min(MAX_JOB_TIMEOUT);
        let deadline = Instant::now() + timeout;
        // The invoker token inherits shutdown; caller cancellation is forwarded
        // into it below, so both phases share one cancellation path.
        let cancel = self.closed.child_token();
        let _on_drop = cancel.clone().drop_guard();
        let source = tokio::select! {
            biased;
            () = caller.cancelled() => {
                cancel.cancel();
                return Err(monty_cancelled());
            },
            () = self.closed.cancelled() => return Err(monty_cancelled()),
            result = tokio::time::timeout_at(deadline, source_read) => match result {
                Ok(source) => source?,
                Err(_) => return Err(monty_timed_out()),
            },
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining < MIN_JOB_TIMEOUT {
            return Err(monty_timed_out());
        }
        let job = Job {
            kind: self.invoker.kind(),
            spec: json!({"source": source}),
            timeout: remaining,
        };
        let env = Env::new();
        let invocation = self
            .invoker
            .invoke_value(&job, &input, &env, cancel.clone());
        tokio::pin!(invocation);
        tokio::select! {
            biased;
            () = caller.cancelled() => {
                cancel.cancel();
                invocation.await
            },
            result = &mut invocation => result,
        }
    }
}

fn monty_cancelled() -> sc_error::Error {
    sc_error::Error::from_code(monty_invoke::codes::CANCELLED, "Monty invocation cancelled")
}

fn monty_timed_out() -> sc_error::Error {
    sc_error::Error::from_code(monty_invoke::codes::TIMED_OUT, "Monty invocation timed out")
}

fn source_worker_error(error: tokio::task::JoinError) -> sc_error::Error {
    error::script()
        .with_message(format!("source read worker failed: {error}"))
        .with_source(error)
}

#[cfg(test)]
mod deadline_tests {
    use super::*;
    use sc_command::OpName;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tokio::sync::{mpsc, oneshot};

    struct Dropped(Arc<AtomicBool>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn source_read_and_script_share_one_deadline() {
        let (source_started, mut source_started_rx) = oneshot::channel();
        let (source_tx, source_rx) = oneshot::channel();
        let (host_started, mut host_started_rx) = mpsc::unbounded_channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let host_dropped = dropped.clone();
        let invoker = MontyInvoker::new(Default::default())
            .with_async_host_fn("hold", move |ctx, _| {
                let (started, dropped) = (host_started.clone(), host_dropped.clone());
                let deadline = ctx.deadline;
                Box::pin(async move {
                    let _dropped = Dropped(dropped);
                    let _ = started.send(deadline);
                    std::future::pending::<Result<Value, sc_error::Error>>().await
                })
            })
            .unwrap();
        let runner = MontyRunner::new(invoker);
        let endpoint = ScriptEndpoint::new(
            OpName::new("example.script").unwrap(),
            Script::Monty(PathBuf::new()),
        )
        .timeout(Duration::from_secs(30));
        let start = Instant::now();
        let source_read = async move {
            let _ = source_started.send(());
            source_rx.await.map_err(|_| monty_cancelled())
        };
        let invocation =
            runner.run_with_source(&endpoint, json!({}), CancellationToken::new(), source_read);
        tokio::pin!(invocation);
        tokio::select! {
            biased;
            result = &mut invocation => panic!("call ended before source was supplied: {result:?}"),
            started = &mut source_started_rx => assert!(started.is_ok()),
        }
        tokio::time::advance(Duration::from_secs(20)).await;
        source_tx.send("hold(input)".into()).unwrap();
        let host_deadline = tokio::select! {
            biased;
            result = &mut invocation => panic!("call ended before host entry: {result:?}"),
            deadline = host_started_rx.recv() => deadline.expect("host entry signal was dropped"),
        };
        assert_eq!(host_deadline, start + Duration::from_secs(30));
        tokio::time::advance(Duration::from_secs(10)).await;
        assert!(matches!(invocation.await, Err(e) if e.code() == monty_invoke::codes::TIMED_OUT));
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn source_read_leaving_less_than_minimum_budget_times_out() {
        let (source_started, mut source_started_rx) = oneshot::channel();
        let (source_tx, source_rx) = oneshot::channel();
        let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
        let endpoint = ScriptEndpoint::new(
            OpName::new("example.script").unwrap(),
            Script::Monty(PathBuf::new()),
        )
        .timeout(Duration::from_secs(30));
        let source_read = async move {
            let _ = source_started.send(());
            source_rx.await.map_err(|_| monty_cancelled())
        };
        let invocation =
            runner.run_with_source(&endpoint, json!({}), CancellationToken::new(), source_read);
        tokio::pin!(invocation);
        tokio::select! {
            biased;
            result = &mut invocation => panic!("call ended before source was supplied: {result:?}"),
            started = &mut source_started_rx => assert!(started.is_ok()),
        }
        tokio::time::advance(
            Duration::from_secs(29) + Duration::from_millis(999) + Duration::from_micros(999),
        )
        .await;
        source_tx.send("input".into()).unwrap();
        assert!(matches!(invocation.await, Err(e) if e.code() == monty_invoke::codes::TIMED_OUT));
    }

    #[tokio::test]
    async fn shutdown_during_source_read_returns_invoker_cancellation() {
        let runner = MontyRunner::new(MontyInvoker::new(Default::default()));
        let endpoint = ScriptEndpoint::new(
            OpName::new("example.script").unwrap(),
            Script::Monty(PathBuf::new()),
        );
        let (started, mut started_rx) = oneshot::channel();
        let source = async move {
            let _ = started.send(());
            std::future::pending::<Result<String, sc_error::Error>>().await
        };
        let invocation =
            runner.run_with_source(&endpoint, json!({}), CancellationToken::new(), source);
        tokio::pin!(invocation);
        tokio::select! {
            biased;
            result = &mut invocation => panic!("source read ended before shutdown: {result:?}"),
            signal = &mut started_rx => signal.unwrap(),
        }
        runner.closed.cancel();
        assert_eq!(
            invocation.await.unwrap_err().code(),
            monty_invoke::codes::CANCELLED
        );
    }

    #[tokio::test]
    async fn source_worker_failure_keeps_join_error() {
        let join = tokio::task::spawn_blocking(|| panic!("source worker failure"))
            .await
            .unwrap_err();
        let error = source_worker_error(join);
        assert_eq!(
            crate::ScriptError::of(&error),
            Some(crate::ScriptError::Script {})
        );
        assert!(error.message().contains("source read worker failed"));
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .is::<tokio::task::JoinError>()
        );
    }
}
