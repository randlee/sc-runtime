use crate::{Env, EnvSourceName, EnvSources, Job, JobEnv, JobKind, Output, codes};
use serde::Deserialize;
use std::collections::btree_map::{BTreeMap, Entry};
use std::path::Path;
use tokio_util::sync::CancellationToken;

#[async_trait::async_trait]
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), sc_error::Error>;
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, sc_error::Error>;
}
#[derive(Default)]
pub struct Invokers {
    items: BTreeMap<JobKind, Box<dyn Invoker>>,
    sources: EnvSources,
}
impl Invokers {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(&mut self, invoker: Box<dyn Invoker>) -> Result<(), sc_error::Error> {
        match self.items.entry(invoker.kind()) {
            Entry::Vacant(entry) => {
                entry.insert(invoker);
                Ok(())
            }
            Entry::Occupied(entry) => Err(codes::duplicate_kind(entry.key().as_str())),
        }
    }
    /// Read the named environment sources and defaults.
    #[must_use]
    pub fn env_sources(&self) -> &EnvSources {
        &self.sources
    }
    /// Mutable access to the named environment sources and defaults.
    pub fn env_sources_mut(&mut self) -> &mut EnvSources {
        &mut self.sources
    }
    /// Resolve the job environment before entering the invoker and its timeout.
    pub async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, sc_error::Error> {
        let invoker = self
            .get(&job.kind)
            .ok_or_else(|| codes::unknown_kind(job.kind.as_str()))?;
        invoker.validate(&job.spec)?;
        let options =
            EnvOptions::deserialize(&job.spec).map_err(|e| codes::invalid_spec(e.to_string()))?;
        let resolved = self
            .sources
            .resolve(
                &job.kind,
                options.cwd.as_deref().map(Path::new),
                options.env_source.as_ref(),
                &options.env_passthrough,
                &options.env,
                env,
            )
            .await?;
        invoker.invoke(job, input, &resolved, cancel).await
    }
    pub fn get(&self, kind: &JobKind) -> Option<&dyn Invoker> {
        self.items.get(kind).map(Box::as_ref)
    }
}
#[derive(Default, Deserialize)]
struct EnvOptions {
    #[serde(default)]
    env_source: Option<EnvSourceName>,
    #[serde(default)]
    env: JobEnv,
    #[serde(default)]
    env_passthrough: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
}
macro_rules! spec_invoker {
    ($name:ident, $kind:literal, $parse:path) => {
        pub struct $name;
        #[async_trait::async_trait]
        impl Invoker for $name {
            fn kind(&self) -> JobKind {
                JobKind($kind.to_owned())
            }
            fn validate(&self, spec: &serde_json::Value) -> Result<(), sc_error::Error> {
                $parse(&crate::spec::kind_spec(spec))
                    .map(|_| ())
                    .map_err(crate::bound_error)
            }
            async fn invoke(
                &self,
                job: &Job,
                input: &serde_json::Value,
                env: &Env,
                cancel: CancellationToken,
            ) -> Result<Output, sc_error::Error> {
                let spec =
                    $parse(&crate::spec::kind_spec(&job.spec)).map_err(crate::bound_error)?;
                crate::spec::execute(job, spec, input, env, cancel)
                    .await
                    .map_err(crate::bound_error)
            }
        }
    };
}
spec_invoker!(ProcessInvoker, "process", crate::spec::process);
spec_invoker!(PythonInvoker, "python", crate::spec::python);
