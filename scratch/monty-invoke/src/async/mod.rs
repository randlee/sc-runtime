use crate::MontyInvoker;
use sc_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, JobKind, Output};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

#[async_trait::async_trait]
impl Invoker for MontyInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("monty").expect("literal kind")
    }
    fn validate(&self, spec: &Value) -> Result<(), InvokeError> {
        self.source(spec).map(|_| ())
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        let (invoker, job, input, env) = (self.clone(), job.clone(), input.clone(), env.clone());
        tokio::task::spawn_blocking(move || invoker.execute(&job, &input, &env, &cancel))
            .await
            .map_err(|error| crate::error(ErrorKind::Panicked, error.to_string()))?
    }
}
