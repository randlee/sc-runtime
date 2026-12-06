//! Blocking callers use the same supervisor on a dedicated runtime thread.
use crate::{Env, ErrorKind, InvokeError, Job, JobKind, Output};
use std::collections::btree_map::{BTreeMap, Entry};
use tokio_util::sync::CancellationToken;
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError>;
    fn invoke(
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
                ErrorKind::DuplicateKind,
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
fn run(
    job: &Job,
    launch: crate::spec::ProcessSpec,
    input: &serde_json::Value,
    env: &Env,
    cancel: CancellationToken,
) -> Result<Output, InvokeError> {
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| InvokeError::new(ErrorKind::SpawnFailed, e.to_string()))?;
                runtime.block_on(crate::spec::execute(job, launch, input, env, cancel))
            })
            .join()
            .unwrap_or_else(|_| {
                Err(InvokeError::new(
                    ErrorKind::Panicked,
                    "supervisor thread panicked",
                ))
            })
    })
}
impl Invoker for ProcessInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("process").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
        crate::spec::process(spec).map(|_| ())
    }
    fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        run(job, crate::spec::process(&job.spec)?, input, env, cancel)
    }
}
impl Invoker for PythonInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("python").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
        crate::spec::python(spec).map(|_| ())
    }
    fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, InvokeError> {
        run(job, crate::spec::python(&job.spec)?, input, env, cancel)
    }
}
