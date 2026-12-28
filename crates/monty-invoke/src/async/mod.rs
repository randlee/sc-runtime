use crate::Error;
use crate::MontyInvoker;
use crate::engine::Step;
use sc_invoke::{Env, Invoker, Job, JobKind, Output};
use serde_json::Value;
use std::sync::Arc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[async_trait::async_trait]
impl Invoker for MontyInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("monty").expect("literal kind")
    }
    fn validate(&self, spec: &Value) -> Result<(), Error> {
        (|| {
            self.state
                .compiled(crate::source(spec)?)
                .map(|_| ())
                .map_err(|failure| match sc_invoke::InvokeError::of(&failure) {
                    Some(sc_invoke::InvokeError::Panicked { detail }) => {
                        crate::invalid_spec(detail)
                    }
                    _ => crate::invalid_spec(failure.message()),
                })
        })()
        .map_err(sc_invoke::bound_error)
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, Error> {
        // Time spent queued for the blocking worker counts against the job.
        async {
            let deadline = crate::engine::deadline_at(Instant::now(), job.timeout)?;
            crate::engine::rows(
                self.invoke_started(job, input, env, cancel, deadline)
                    .await?,
            )
        }
        .await
        .map_err(sc_invoke::bound_error)
    }
}
impl MontyInvoker {
    /// Like [`Invoker::invoke`], but returns the script's final expression as
    /// any JSON value (object, scalar or list) instead of a list of objects.
    pub async fn invoke_value(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Value, Error> {
        async {
            let deadline = crate::engine::deadline_at(Instant::now(), job.timeout)?;
            self.invoke_started(job, input, env, cancel, deadline).await
        }
        .await
        .map_err(sc_invoke::bound_error)
    }
    pub(crate) async fn invoke_started(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
        deadline: Instant,
    ) -> Result<Value, Error> {
        let state = self.state.clone();
        let (job, input) = (job.clone(), input.clone());
        let env = Arc::new(env.clone());
        let mut step = {
            let (state, env, cancel) = (state.clone(), env.clone(), cancel.clone());
            blocking(move || state.begin(&job, &input, &env, &cancel, deadline)).await??
        };
        loop {
            let pending = match step {
                Step::Done(output) => return Ok(output),
                Step::Await(pending) => pending,
            };
            // The blocking worker is released while the host function runs.
            let reply = pending.host.wait(&env, &cancel, deadline).await?;
            let (state, env, cancel) = (state.clone(), env.clone(), cancel.clone());
            step =
                blocking(move || state.finish(pending.suspended, &reply, &env, &cancel, deadline))
                    .await??;
        }
    }
}
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Error> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|error| crate::panicked(format!("runtime panic: {error}")))
}
