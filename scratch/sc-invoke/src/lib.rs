//! Scratch size proof of the phase-h invocation boundary.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct JobKind(String);
impl JobKind {
    pub fn new(name: &str) -> Result<Self, InvokeError> {
        if !(1..=32).contains(&name.len())
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(InvokeError::new(
                ErrorKind::InvalidSpec,
                "kind must be 1..=32 lowercase letters, digits or hyphens",
            ));
        }
        Ok(Self(name.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for JobKind {
    type Error = InvokeError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}
impl From<JobKind> for String {
    fn from(value: JobKind) -> Self {
        value.0
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub kind: JobKind,
    pub spec: serde_json::Value,
    pub timeout: Duration,
}
pub type Env = BTreeMap<String, String>;
pub type Output = Vec<serde_json::Value>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvokeError {
    pub kind: ErrorKind,
    pub message: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    InvalidSpec,
    UnknownKind,
    DuplicateKind,
    SpawnFailed,
    Exited { code: Option<i32> },
    BadOutput { line: usize },
    Panicked,
    TimedOut,
    Cancelled,
}
impl InvokeError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        let mut message = message.into();
        let mut end = message.len().min(4096);
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
        Self { kind, message }
    }
}
impl std::fmt::Display for InvokeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}
impl std::error::Error for InvokeError {}
#[cfg(feature = "async")]
#[path = "async/mod.rs"]
pub mod r#async;
mod process;
mod spec;
#[cfg(feature = "async")]
pub use r#async::{Invoker, Invokers, ProcessInvoker, PythonInvoker};
#[cfg(feature = "sync")]
pub mod sync;
#[cfg(all(feature = "sync", not(feature = "async")))]
pub use sync::{Invoker, Invokers, ProcessInvoker, PythonInvoker};
