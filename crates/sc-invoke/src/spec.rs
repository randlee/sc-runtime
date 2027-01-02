use crate::{
    Env, Job, Output, codes,
    process::{ChildSpec, StopReason, supervise},
};
use serde::Deserialize;
use serde_json::Value;
use std::{borrow::Cow, ffi::OsString, path::PathBuf, time::Duration};
use tokio_util::sync::CancellationToken;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProcessSpec {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PythonSpec {
    script: String,
    #[serde(default)]
    args: Vec<String>,
    cwd: Option<String>,
    interpreter: Option<String>,
}
pub(crate) fn kind_spec(spec: &Value) -> Cow<'_, Value> {
    const FRAMEWORK_KEYS: [&str; 3] = ["env_source", "env", "env_passthrough"];
    let Some(object) = spec.as_object() else {
        return Cow::Borrowed(spec);
    };
    if !FRAMEWORK_KEYS.iter().any(|key| object.contains_key(*key)) {
        return Cow::Borrowed(spec);
    }
    let mut object = object.clone();
    for key in FRAMEWORK_KEYS {
        object.remove(key);
    }
    Cow::Owned(Value::Object(object))
}
pub(crate) fn process(spec: &Value) -> Result<ProcessSpec, sc_error::Error> {
    validate(ProcessSpec::deserialize(spec).map_err(|e| codes::invalid_spec(e.to_string()))?)
}
fn validate(spec: ProcessSpec) -> Result<ProcessSpec, sc_error::Error> {
    let (program, args) = spec
        .argv
        .split_first()
        .map_or(("", &[][..]), |(p, a)| (p.as_str(), a));
    validate_command(program, args.iter().chain(spec.cwd.iter()))?;
    Ok(spec)
}
pub(crate) fn validate_command<'a>(
    program: &str,
    mut args: impl Iterator<Item = &'a String>,
) -> Result<(), sc_error::Error> {
    let first = std::path::Path::new(program);
    if first.as_os_str().is_empty()
        || (first.is_relative() && first.components().count() > 1)
        || program.contains('\0')
        || args.any(|s| s.contains('\0'))
    {
        return Err(codes::invalid_spec(
            "argv[0] must be an absolute path or a bare name, and no argument may contain NUL",
        ));
    }
    Ok(())
}
pub(crate) fn python(spec: &Value) -> Result<ProcessSpec, sc_error::Error> {
    let spec = PythonSpec::deserialize(spec).map_err(|e| codes::invalid_spec(e.to_string()))?;
    if spec.script.is_empty() {
        return Err(codes::invalid_spec("script must not be empty"));
    }
    let mut argv = vec![
        spec.interpreter.unwrap_or_else(|| "python3".into()),
        spec.script,
    ];
    argv.extend(spec.args);
    validate(ProcessSpec {
        argv,
        cwd: spec.cwd,
    })
}
trait Supervisor {
    fn supervise(
        &self,
        spec: &ChildSpec<'_>,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> impl std::future::Future<Output = std::io::Result<crate::process::Captured>> + Send;
}

struct ProcessSupervisor;

impl Supervisor for ProcessSupervisor {
    async fn supervise(
        &self,
        spec: &ChildSpec<'_>,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> std::io::Result<crate::process::Captured> {
        supervise(spec, stop_reason(timeout, cancel)).await
    }
}

pub(crate) async fn execute(
    job: &Job,
    launch: ProcessSpec,
    input: &Value,
    env: &Env,
    cancel: CancellationToken,
) -> Result<Output, sc_error::Error> {
    execute_with(job, launch, input, env, cancel, &ProcessSupervisor).await
}

async fn execute_with<S: Supervisor>(
    job: &Job,
    launch: ProcessSpec,
    input: &Value,
    env: &Env,
    cancel: CancellationToken,
    supervisor: &S,
) -> Result<Output, sc_error::Error> {
    if !(Duration::from_millis(1)..=Duration::from_secs(86400)).contains(&job.timeout) {
        return Err(codes::invalid_spec("timeout must be 1ms..=24h"));
    }
    if env
        .iter()
        .any(|(key, value)| key.is_empty() || key.contains(['=', '\0']) || value.contains('\0'))
    {
        return Err(codes::invalid_spec("invalid environment entry"));
    }
    if cancel.is_cancelled() {
        return Err(codes::cancelled("invoke cancelled"));
    }
    let program =
        resolve_program(&launch.argv[0]).map_err(|e| codes::spawn_failed(e.to_string()))?;
    let cwd = match launch.cwd {
        Some(path) => PathBuf::from(path),
        None => std::env::current_dir().map_err(|e| codes::invalid_spec(e.to_string()))?,
    };
    let input = serde_json::to_vec(input).map_err(|e| codes::invalid_spec(e.to_string()))?;
    let spec = ChildSpec {
        program: &program,
        args: launch.argv[1..].iter().map(OsString::from).collect(),
        cwd: &cwd,
        input: &input,
        env,
    };
    let captured = supervisor
        .supervise(&spec, job.timeout, cancel)
        .await
        .map_err(|e| codes::spawn_failed(e.to_string()))?;
    let status = captured.outcome.map_err(|(kind, message)| match kind {
        StopReason::TimedOut => codes::timed_out(&message),
        StopReason::Cancelled => codes::cancelled(&message),
    })?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&captured.stderr.bytes);
        return Err(match status.code() {
            Some(code) => codes::exited(i64::from(code), &stderr),
            None => codes::killed(&stderr),
        });
    }
    if captured.stdout.truncated {
        let item = 1 + captured
            .stdout
            .bytes
            .iter()
            .filter(|&&c| c == b'\n')
            .count();
        return Err(codes::bad_output(item, "stdout exceeds MAX_OUTPUT_BYTES"));
    }
    output(&captured.stdout.bytes)
}
fn output(stdout: &[u8]) -> Result<Output, sc_error::Error> {
    stdout
        .split(|&c| c == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
        .map(|(line, bytes)| {
            serde_json::from_slice::<Value>(bytes)
                .ok()
                .filter(Value::is_object)
                .ok_or_else(|| codes::bad_output(line + 1, "stdout line must be a JSON object"))
        })
        .collect()
}
pub(crate) fn resolve_program(program: &str) -> std::io::Result<PathBuf> {
    let program = PathBuf::from(program);
    if program.is_absolute() {
        return Ok(program);
    }
    let cwd = std::env::current_dir()?;
    let path = std::env::var_os("PATH").ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "launch PATH unavailable")
    })?;
    for dir in std::env::split_paths(&path) {
        let candidate = cwd.join(dir).join(&program);
        if candidate.is_file() {
            return Ok(candidate);
        }
        #[cfg(windows)]
        for extension in std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
        {
            let candidate = PathBuf::from(format!("{}{extension}", candidate.display()));
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "configured executable not found on launch PATH",
    ))
}

pub(crate) async fn stop_reason(
    timeout: impl Into<Option<Duration>>,
    cancel: CancellationToken,
) -> StopReason {
    let Some(timeout) = timeout.into() else {
        cancel.cancelled().await;
        return StopReason::Cancelled;
    };
    match tokio::time::timeout(timeout, cancel.cancelled()).await {
        Ok(()) => StopReason::Cancelled,
        Err(_) => StopReason::TimedOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::Future, task::Poll};
    #[tokio::test]
    async fn execute_with_forwards_job_timeout_and_child_spec_to_supervisor() {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;

        type Observation = (
            Duration,
            PathBuf,
            Vec<OsString>,
            PathBuf,
            Vec<u8>,
            Env,
            bool,
        );
        struct Recorder(std::sync::Mutex<Option<Observation>>);
        impl Supervisor for Recorder {
            async fn supervise(
                &self,
                spec: &ChildSpec<'_>,
                timeout: Duration,
                cancel: CancellationToken,
            ) -> std::io::Result<crate::process::Captured> {
                *self.0.lock().unwrap() = Some((
                    timeout,
                    spec.program.to_owned(),
                    spec.args.clone(),
                    spec.cwd.to_owned(),
                    spec.input.to_vec(),
                    spec.env.clone(),
                    cancel.is_cancelled(),
                ));
                Ok(crate::process::Captured {
                    outcome: Ok(std::process::ExitStatus::from_raw(0)),
                    stdout: crate::process::Capped {
                        bytes: b"{\"ok\":true}\n".to_vec(),
                        truncated: false,
                    },
                    stderr: crate::process::Capped::default(),
                })
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("test-program");
        let input = serde_json::json!({"value": 42});
        let env = Env::from([("KEY".into(), "value".into())]);
        let job = Job {
            kind: crate::JobKind::new("process").unwrap(),
            spec: serde_json::json!({"argv": [program, "argument"], "cwd": dir.path()}),
            timeout: Duration::from_secs(37),
        };
        let recorder = Recorder(std::sync::Mutex::new(None));
        let result = execute_with(
            &job,
            process(&job.spec).unwrap(),
            &input,
            &env,
            CancellationToken::new(),
            &recorder,
        )
        .await
        .unwrap();
        assert_eq!(result, vec![serde_json::json!({"ok": true})]);
        assert_eq!(
            recorder.0.lock().unwrap().take().unwrap(),
            (
                job.timeout,
                program,
                vec![OsString::from("argument")],
                dir.path().to_owned(),
                serde_json::to_vec(&input).unwrap(),
                env,
                false
            ),
        );
    }

    #[cfg(unix)]
    mod tree {
        include!("../tests/support/tree.rs");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn execute_with_timeout_kills_a_ready_child_and_grandchild() {
        use std::sync::{Mutex, OnceLock};
        use tokio::sync::oneshot;

        struct Controlled {
            timeout: OnceLock<Duration>,
            expiry: Mutex<Option<oneshot::Receiver<()>>>,
        }

        impl Supervisor for Controlled {
            async fn supervise(
                &self,
                spec: &ChildSpec<'_>,
                timeout: Duration,
                _cancel: CancellationToken,
            ) -> std::io::Result<crate::process::Captured> {
                self.timeout.set(timeout).unwrap();
                let expiry = self.expiry.lock().unwrap().take().unwrap();
                supervise(spec, async {
                    expiry.await.unwrap();
                    StopReason::TimedOut
                })
                .await
            }
        }

        let _guard = hexide_testing::HangGuard::new();
        let (expire, expiry) = oneshot::channel();
        let timeout = Duration::from_millis(1);
        let tree = tree::start(timeout, |job| {
            tokio::spawn(async move {
                let supervisor = Controlled {
                    timeout: OnceLock::new(),
                    expiry: Mutex::new(Some(expiry)),
                };
                let result = execute_with(
                    &job,
                    process(&job.spec).unwrap(),
                    &Value::Null,
                    &Env::new(),
                    CancellationToken::new(),
                    &supervisor,
                )
                .await;
                assert_eq!(supervisor.timeout.get(), Some(&job.timeout));
                result
            })
        })
        .await;
        expire.send(()).unwrap();
        assert_eq!(
            tree.task.await.unwrap().unwrap_err().code(),
            codes::TIMED_OUT
        );
        tree::streams_closed(tree.streams).await;
        assert!(!tree::exists(tree.child));
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_checkpoint_and_cancel_have_controlled_inputs() {
        let cancel = CancellationToken::new();
        let expiry = stop_reason(Duration::from_secs(7), cancel);
        tokio::pin!(expiry);
        std::future::poll_fn(|cx| {
            assert!(expiry.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(7)).await;
        assert_eq!(expiry.await, StopReason::TimedOut);
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(
            stop_reason(Duration::from_secs(7), cancel).await,
            StopReason::Cancelled
        );
        let cancel = CancellationToken::new();
        let both = stop_reason(Duration::from_secs(7), cancel.clone());
        tokio::pin!(both);
        std::future::poll_fn(|cx| {
            assert!(both.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(7)).await;
        cancel.cancel();
        assert_eq!(both.await, StopReason::Cancelled);
    }
}
