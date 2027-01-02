//! Async invocation boundary for process and Python jobs.
#![deny(unsafe_code)]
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
#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub kind: JobKind,
    pub spec: serde_json::Value,
    pub timeout: Duration,
}
impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut spec = self.spec.clone();
        if let Some(env) = spec.get_mut("env") {
            *env = match env.as_object() {
                Some(map) => serde_json::Value::Array(
                    map.keys().cloned().map(serde_json::Value::String).collect(),
                ),
                None => serde_json::Value::String("<redacted>".into()),
            };
        }
        f.debug_struct("Job")
            .field("kind", &self.kind)
            .field("spec", &spec)
            .field("timeout", &self.timeout)
            .finish()
    }
}
pub type Env = BTreeMap<String, String>;
pub type Output = Vec<serde_json::Value>;
mod env;
mod invoker;
mod process;
mod session;
pub use session::{
    LaunchSpec, Session, SessionExit, SessionOptions, spawn_session, spawn_session_with,
};
mod spec;
pub use env::{EnvSource, EnvSourceName, EnvSources, JobEnv};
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

#[cfg(test)]
mod debug_tests {
    #[test]
    fn job_debug_lists_environment_names_without_values() {
        let job = super::Job {
            kind: super::JobKind::new("process").unwrap(),
            spec: serde_json::json!({"argv": ["tool"], "env": {"TOKEN": "private-secret"}}),
            timeout: std::time::Duration::from_secs(1),
        };
        let debug = format!("{job:?}");
        assert!(debug.contains("TOKEN"));
        assert!(!debug.contains("private-secret"));
        let mut malformed = job;
        malformed.spec["env"] = serde_json::json!("private-secret");
        assert!(!format!("{malformed:?}").contains("private-secret"));
    }
}
