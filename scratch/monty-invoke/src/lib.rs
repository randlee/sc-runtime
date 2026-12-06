//! Phase-h scratch: compile-once Monty jobs and explicit host dispatch.
use monty::MontyRun;
use monty_types::ResourceLimits;
use sc_invoke::{ErrorKind, InvokeError};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(feature = "async")]
#[path = "async/mod.rs"]
mod asynchronous;
mod engine;
#[cfg(feature = "sync")]
mod sync;
mod value;

pub type HostFn = Arc<dyn Fn(Value) -> Result<Value, InvokeError> + Send + Sync>;

#[derive(Clone)]
pub struct MontyInvoker {
    limits: ResourceLimits,
    hosts: BTreeMap<String, HostFn>,
}
impl MontyInvoker {
    pub fn new(limits: ResourceLimits) -> Self {
        Self {
            limits,
            hosts: BTreeMap::new(),
        }
    }
    pub fn with_host_fn(mut self, name: &str, f: HostFn) -> Result<Self, InvokeError> {
        if name.is_empty()
            || name == "input"
            || !name
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
            || self.hosts.contains_key(name)
        {
            return Err(error(
                ErrorKind::InvalidSpec,
                "invalid or duplicate host function name",
            ));
        }
        self.hosts.insert(name.to_owned(), f);
        Ok(self)
    }
    fn source<'a>(&self, spec: &'a Value) -> Result<&'a str, InvokeError> {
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
}

type Cache = BTreeMap<[u8; 32], Result<MontyRun, String>>;
fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}
fn compiled(source: &str) -> Result<MontyRun, InvokeError> {
    let hash = Sha256::digest(source.as_bytes()).into();
    let mut entries = cache().lock().unwrap_or_else(|poison| poison.into_inner());
    entries
        .entry(hash)
        .or_insert_with(|| {
            #[cfg(test)]
            record_compile(hash);
            MontyRun::new(
                source.to_owned(),
                "hook.py",
                vec!["input".to_owned()],
                Default::default(),
            )
            .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(|message| error(ErrorKind::Panicked, message))
}
fn error(kind: ErrorKind, message: impl Into<String>) -> InvokeError {
    InvokeError::new(kind, message)
}
#[cfg(test)]
mod tests;
#[cfg(test)]
fn compile_counts() -> &'static Mutex<BTreeMap<[u8; 32], usize>> {
    static COUNTS: OnceLock<Mutex<BTreeMap<[u8; 32], usize>>> = OnceLock::new();
    COUNTS.get_or_init(|| Mutex::new(BTreeMap::new()))
}
#[cfg(test)]
fn record_compile(hash: [u8; 32]) {
    *compile_counts().lock().unwrap().entry(hash).or_default() += 1;
}
