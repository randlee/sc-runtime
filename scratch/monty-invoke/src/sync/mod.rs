use crate::MontyInvoker;
use sc_invoke::{Env, InvokeError, Job, JobKind, Output};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

impl sc_invoke::sync::Invoker for MontyInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("monty").expect("literal kind")
    }
    fn validate(&self, spec: &Value) -> Result<(), InvokeError> {
        self.source(spec).map(|_| ())
    }
    fn invoke(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        self.execute(job, input, env, &cancel)
    }
}
