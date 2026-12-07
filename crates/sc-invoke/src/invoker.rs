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
macro_rules! spec_invoker {
    ($name:ident, $kind:literal, $parse:path) => {
        pub struct $name;
        #[async_trait::async_trait]
        impl Invoker for $name {
            fn kind(&self) -> JobKind {
                JobKind::new($kind).unwrap()
            }
            fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
                $parse(spec).map(|_| ())
            }
            async fn invoke(
                &self,
                job: &Job,
                input: &serde_json::Value,
                env: &Env,
                cancel: CancellationToken,
            ) -> Result<Output, InvokeError> {
                crate::spec::execute(job, $parse(&job.spec)?, input, env, cancel).await
            }
        }
    };
}
spec_invoker!(ProcessInvoker, "process", crate::spec::process);
spec_invoker!(PythonInvoker, "python", crate::spec::python);
