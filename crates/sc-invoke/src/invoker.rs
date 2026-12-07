use crate::{Env, InvokeError, Job, JobKind, Output};
use std::collections::btree_map::{BTreeMap, Entry};
use tokio_util::sync::CancellationToken;

#[async_trait::async_trait]
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError>;
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError>;
}
#[derive(Default)]
pub struct Invokers {
    items: BTreeMap<JobKind, Box<dyn Invoker>>,
}
impl Invokers {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(&mut self, invoker: Box<dyn Invoker>) -> Result<(), InvokeError> {
        match self.items.entry(invoker.kind()) {
            Entry::Vacant(entry) => {
                entry.insert(invoker);
                Ok(())
            }
            Entry::Occupied(_) => Err(InvokeError::new(
                crate::ErrorKind::DuplicateKind,
                "kind already registered",
            )),
        }
    }
    pub fn get(&self, kind: &JobKind) -> Option<&dyn Invoker> {
        self.items.get(kind).map(Box::as_ref)
    }
}
pub struct ProcessInvoker;
pub struct PythonInvoker;
#[async_trait::async_trait]
impl Invoker for ProcessInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("process").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
        crate::spec::process(spec).map(|_| ())
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        crate::spec::execute(job, crate::spec::process(&job.spec)?, input, env, cancel).await
    }
}
#[async_trait::async_trait]
impl Invoker for PythonInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("python").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
        crate::spec::python(spec).map(|_| ())
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        crate::spec::execute(job, crate::spec::python(&job.spec)?, input, env, cancel).await
    }
}
