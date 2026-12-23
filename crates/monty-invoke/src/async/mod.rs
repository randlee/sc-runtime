use crate::MontyInvoker;
use sc_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, JobKind, Output};
use serde_json::Value;
use std::time::Instant;
use tokio_util::sync::CancellationToken;

#[async_trait::async_trait]
impl Invoker for MontyInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("monty").expect("literal kind")
    }
    fn validate(&self, spec: &Value) -> Result<(), InvokeError> {
        self.state
            .compiled(crate::source(spec)?)
            .map(|_| ())
            .map_err(|failure| crate::error(ErrorKind::InvalidSpec, failure.message))
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        // Time spent queued for the blocking worker counts against the job.
        let deadline = crate::engine::deadline_at(Instant::now(), job.timeout)?;
        self.invoke_started(job, input, env, cancel, deadline).await
    }
}
impl MontyInvoker {
    pub(crate) async fn invoke_started(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
        deadline: Instant,
    ) -> Result<Output, InvokeError> {
        let (state, job, input, env) =
            (self.state.clone(), job.clone(), input.clone(), env.clone());
        tokio::task::spawn_blocking(move || state.execute_at(&job, &input, &env, &cancel, deadline))
            .await
            .map_err(|error| crate::error(ErrorKind::Panicked, format!("runtime panic: {error}")))?
    }
}
