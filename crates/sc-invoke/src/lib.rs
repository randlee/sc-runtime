//! Async invocation boundary for process and Python jobs.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};
pub mod codes;
pub use codes::InvokeError;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct JobKind(String);
impl JobKind {
    pub fn new(name: &str) -> Result<Self, sc_error::Error> {
        if !(1..=32).contains(&name.len())
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(codes::invalid_spec(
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
    type Error = sc_error::Error;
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
mod invoker;
mod process;
mod spec;
pub use invoker::{Invoker, Invokers, ProcessInvoker, PythonInvoker};
const MAX_ERROR_MESSAGE_BYTES: usize = 4096;

/// Bounds an invocation failure's message to 4096 UTF-8 bytes, retaining its
/// structured code, details, hints and source. [REQ-INV-0011]
pub fn bound_error(error: sc_error::Error) -> sc_error::Error {
    let message = error.message();
    if message.len() <= MAX_ERROR_MESSAGE_BYTES {
        return error;
    }
    let bounded = message[..message.floor_char_boundary(MAX_ERROR_MESSAGE_BYTES)].to_owned();
    error.with_message(bounded)
}

/// Per-stream capture limit; streams are drained past it.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
