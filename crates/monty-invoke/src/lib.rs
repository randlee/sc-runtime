//! Phase-h revision 3: cached bytecode, fresh heaps and explicit host context.
use monty::MontyRun;
use monty_types::ResourceLimits;
pub use sc_invoke::{Env, ErrorKind, InvokeError, Invoker, Job, JobKind, Output};

/// Shortest job timeout the invoker accepts.
pub const MIN_JOB_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1);
/// Longest job timeout the invoker accepts.
pub const MAX_JOB_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(86_400);
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[path = "async/mod.rs"]
mod asynchronous;
mod engine;
mod value;

/// Per-call context handed to every host function (REQ-MINV-0006).
pub struct HostCtx<'a> {
    pub env: &'a Env,
    pub deadline: Instant,
    pub cancel: &'a CancellationToken,
}
/// Synchronous host function; runs on the blocking worker.
pub type HostFn = Arc<dyn Fn(&HostCtx<'_>, Value) -> Result<Value, InvokeError> + Send + Sync>;
/// Future returned by an asynchronous host function.
pub type HostFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, InvokeError>> + Send + 'a>>;
/// Asynchronous host function; awaited on the tokio runtime, off the blocking
/// worker (REQ-MINV-0003).
pub type AsyncHostFn = Arc<dyn for<'a> Fn(&'a HostCtx<'a>, Value) -> HostFuture<'a> + Send + Sync>;

#[derive(Clone)]
enum Host {
    Sync(HostFn),
    Async(AsyncHostFn),
}

pub struct MontyInvoker {
    state: Arc<State>,
}
struct State {
    limits: ResourceLimits,
    hosts: BTreeMap<String, Host>,
    cache: Mutex<BTreeMap<[u8; 32], Result<MontyRun, String>>>,
    #[cfg(test)]
    compiles: std::sync::atomic::AtomicUsize,
}
impl MontyInvoker {
    pub fn new(limits: ResourceLimits) -> Self {
        Self {
            state: Arc::new(State {
                limits,
                hosts: BTreeMap::new(),
                cache: Mutex::new(BTreeMap::new()),
                #[cfg(test)]
                compiles: std::sync::atomic::AtomicUsize::new(0),
            }),
        }
    }
    /// Registers a synchronous host function that runs on the blocking worker.
    pub fn with_host_fn(self, name: &str, f: HostFn) -> Result<Self, InvokeError> {
        self.register(name, Host::Sync(f))
    }
    /// Registers an asynchronous host function. At a script call the invoker
    /// leaves the blocking worker, awaits the returned future (abandoning it on
    /// cancel or deadline), then resumes the script.
    pub fn with_async_host_fn<F>(self, name: &str, f: F) -> Result<Self, InvokeError>
    where
        F: for<'a> Fn(&'a HostCtx<'a>, Value) -> HostFuture<'a> + Send + Sync + 'static,
    {
        self.register(name, Host::Async(Arc::new(f)))
    }
    fn register(mut self, name: &str, f: Host) -> Result<Self, InvokeError> {
        let state = Arc::get_mut(&mut self.state)
            .ok_or_else(|| error(ErrorKind::InvalidSpec, "invocation is still running"))?;
        if name.is_empty()
            || name == "input"
            || !name
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
            || state.hosts.contains_key(name)
        {
            return Err(error(
                ErrorKind::InvalidSpec,
                "invalid or duplicate host function name",
            ));
        }
        state.hosts.insert(name.to_owned(), f);
        state.cache = Mutex::default();
        Ok(self)
    }
}
impl State {
    fn compiled(&self, source: &str) -> Result<MontyRun, InvokeError> {
        let hash = Sha256::digest(source.as_bytes()).into();
        let mut entries = self
            .cache
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        entries
            .entry(hash)
            .or_insert_with(|| {
                #[cfg(test)]
                self.compiles
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut names: Vec<_> = self.hosts.keys().cloned().collect();
                names.push("input".to_owned());
                MontyRun::new(source.to_owned(), "hook.py", names, Default::default())
                    .map_err(|error| error.to_string())
            })
            .clone()
            .map_err(|message| error(ErrorKind::Panicked, message))
    }
}
fn source(spec: &Value) -> Result<&str, InvokeError> {
    spec.get("source")
        .and_then(Value::as_str)
        .filter(|source| !source.is_empty())
        .ok_or_else(|| {
            error(
                ErrorKind::InvalidSpec,
                "monty spec requires non-empty source",
            )
        })
}
fn error(kind: ErrorKind, message: impl Into<String>) -> InvokeError {
    let mut message = message.into();
    let mut end = message.len().min(4096);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    InvokeError { kind, message }
}
#[cfg(test)]
mod tests;
