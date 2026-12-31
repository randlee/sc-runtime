//! Scratch API design for phase-n. Not a product implementation.
//! ProcessSpec is adapted from src/spec.rs at 1edfd73.
use sc_invoke::{Env, codes};
use serde::Deserialize;
use std::{future::Future, path::Path, pin::Pin, process::ExitStatus, sync::Arc};
use tokio::io::AsyncWrite;
use tokio_util::sync::CancellationToken;

/// Process parameters; adding env fields preserves existing JSON through defaults.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessSpec {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    #[serde(default)]
    pub env_passthrough: Vec<String>,
    #[serde(default)]
    pub env: Env,
}

/// Resolves one caller-selected base layer. D2 decides implementations and caching.
pub trait EnvSource: Send + Sync {
    fn for_cwd(&self, cwd: &Path) -> Result<Env, sc_error::Error>;
}

/// Source < selected host snapshot < job map < caller map. No implicit host inheritance.
pub fn resolve_env(
    cwd: &Path,
    source: Option<&dyn EnvSource>,
    host_snapshot: &Env,
    passthrough: &[String],
    job: &Env,
    caller: &Env,
) -> Result<Env, sc_error::Error> {
    let mut merged = match source {
        Some(source) => source.for_cwd(cwd)?,
        None => Env::new(),
    };
    for key in passthrough {
        if key.is_empty() || key.contains(['=', '\0']) {
            return Err(codes::invalid_spec("invalid environment passthrough name"));
        }
        if let Some(value) = host_snapshot.get(key) {
            merged.insert(key.clone(), value.clone());
        }
    }
    merged.extend(job.clone());
    merged.extend(caller.clone());
    if merged
        .iter()
        .any(|(key, value)| key.is_empty() || key.contains(['=', '\0']) || value.contains('\0'))
    {
        return Err(codes::invalid_spec("invalid environment entry"));
    }
    Ok(merged)
}

/// A caller-owned stdout stream; implementation must enforce a per-line bound.
pub trait SessionLines: Send {
    fn next_line(&mut self)
    -> impl Future<Output = Result<Option<String>, sc_error::Error>> + Send;
}

/// Terminal status and bounded diagnostics after the tree is reaped.
pub struct SessionExit {
    pub status: ExitStatus,
    pub stderr: Vec<u8>,
    pub stderr_truncated: bool,
}

/// Owns the process tree. Dropping initiates termination; explicit wait/kill reaps it.
pub trait Session: Send {
    type Stdin: AsyncWrite + Unpin + Send;
    type Stdout: SessionLines;
    fn take_stdin(&mut self) -> Option<Self::Stdin>;
    fn take_stdout(&mut self) -> Option<Self::Stdout>;
    fn wait(&mut self) -> impl Future<Output = Result<SessionExit, sc_error::Error>> + Send;
    fn kill(&mut self) -> impl Future<Output = Result<SessionExit, sc_error::Error>> + Send;
}

/// Three-argument callable shape for a future concrete `spawn_session` function.
pub type SpawnSession<S> = fn(
    ProcessSpec,
    Env,
    CancellationToken,
) -> Pin<Box<dyn Future<Output = Result<S, sc_error::Error>> + Send>>;

/// A candidate shape for `spawn_session(spec, env, cancel)`; no implementation here.
pub trait SessionSpawner: Send + Sync {
    type Running: Session;
    fn spawn_session(
        &self,
        spec: ProcessSpec,
        env: Env,
        cancel: CancellationToken,
    ) -> impl Future<Output = Result<Self::Running, sc_error::Error>> + Send;
}

/// A named cron callback receives the actual schedule, without mutating process env.
pub type EnvCallback<S> = Arc<dyn Fn(&S) -> Result<Env, sc_error::Error> + Send + Sync>;

/// Candidate addition to Cron; `S` is the existing sc_cron::Schedule.
pub trait CronWithEnvironment<S>: Sized {
    fn with_env_callback(
        self,
        name: &str,
        callback: EnvCallback<S>,
    ) -> Result<Self, sc_error::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Source(Env);
    impl EnvSource for Source {
        fn for_cwd(&self, _: &Path) -> Result<Env, sc_error::Error> {
            Ok(self.0.clone())
        }
    }
    #[test]
    fn overlays_order_and_no_ambient_inheritance() {
        let spec: ProcessSpec = serde_json::from_value(serde_json::json!({"argv":["tool"], "env_passthrough":["SELECTED", "HOST_ONLY", "MISSING"], "env":{"KEY":"job", "SELECTED":"job"}})).unwrap();
        let source = Source(Env::from([
            ("KEY".into(), "source".into()),
            ("BASE".into(), "base".into()),
            ("HOST_ONLY".into(), "source".into()),
        ]));
        let host = Env::from([
            ("SELECTED".into(), "host".into()),
            ("HOST_ONLY".into(), "host".into()),
            ("SECRET".into(), "hidden".into()),
        ]);
        let caller = Env::from([("KEY".into(), "caller".into())]);
        let result = resolve_env(
            Path::new("/work"),
            Some(&source),
            &host,
            &spec.env_passthrough,
            &spec.env,
            &caller,
        )
        .unwrap();
        assert_eq!(
            result,
            Env::from([
                ("BASE".into(), "base".into()),
                ("HOST_ONLY".into(), "host".into()),
                ("KEY".into(), "caller".into()),
                ("SELECTED".into(), "job".into())
            ])
        );
    }
    #[test]
    fn old_spec_deserializes_and_invalid_names_are_rejected() {
        let mut spec: ProcessSpec =
            serde_json::from_value(serde_json::json!({"argv":["tool"]})).unwrap();
        assert!(spec.env_passthrough.is_empty());
        assert!(spec.env.is_empty());
        spec.env_passthrough.push("BAD=NAME".into());
        assert!(
            resolve_env(
                Path::new("/"),
                None,
                &Env::new(),
                &spec.env_passthrough,
                &spec.env,
                &Env::new()
            )
            .is_err()
        );
    }
}
