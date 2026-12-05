//! Both opt-in Monty CLI adapters use the common child supervisor.
//!
//! The blocking feed waits on a oneshot result from an asynchronous supervisor
//! task, which owns pipe I/O and group/job cleanup under the row deadline.

use crate::process::{ChildSpec, supervise_with_correlation};
use sc_command::observability::SharedCanonicalLog;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use std::{fmt, io};

/// Adapter failures never borrow diagnostic codes from application errors.
#[derive(Debug)]
pub(crate) enum ComposeHostError {
    Spawn { program: String, source: io::Error },
    Output { program: String, source: io::Error },
    TimedOut,
}

impl ComposeHostError {
    pub(crate) const fn code(&self) -> &'static str {
        match self {
            Self::Spawn { .. } => crate::constants::CODE_HOST_SPAWN,
            Self::Output { .. } => crate::constants::CODE_HOST_OUTPUT,
            Self::TimedOut => crate::constants::CODE_HOST_TIMEOUT,
        }
    }
    pub(crate) const fn recovery(&self) -> &'static str {
        match self {
            Self::Spawn { .. } => crate::constants::HOST_SPAWN_RECOVERY,
            Self::Output { .. } => crate::constants::HOST_OUTPUT_RECOVERY,
            Self::TimedOut => crate::constants::HOST_TIMEOUT_RECOVERY,
        }
    }
}
impl fmt::Display for ComposeHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn { program, source } => write!(f, "cannot spawn {program}: {source}"),
            Self::Output { program, source } => write!(f, "cannot capture {program}: {source}"),
            Self::TimedOut => f.write_str("CLI row deadline expired"),
        }
    }
}

#[derive(Clone)]
pub(crate) struct ComposeDeadline {
    pub(crate) clock: Arc<dyn crate::Clock>,
    pub(crate) at: Instant,
}

#[derive(Debug)]
pub(crate) struct ComposeRunResult {
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) exit_code: Option<i32>,
}

pub(crate) fn run_cli(
    program: &Path,
    cwd: Option<&Path>,
    args: &[String],
    deadline: ComposeDeadline,
    logger: &SharedCanonicalLog,
    environment: &crate::environment::EnvironmentSnapshot,
    correlation: &crate::RunCorrelation,
) -> Result<ComposeRunResult, ComposeHostError> {
    if deadline.clock.monotonic_now() >= deadline.at {
        return Err(ComposeHostError::TimedOut);
    }
    let spawn_error = |source| ComposeHostError::Spawn {
        program: program.display().to_string(),
        source,
    };
    let resolved = crate::process::resolve_program(program).map_err(spawn_error)?;
    let cwd = cwd.ok_or_else(|| {
        spawn_error(io::Error::other(
            "working directory unavailable at configuration",
        ))
    })?;
    let spec = ChildSpec {
        program: &resolved,
        args: args.iter().map(Into::into).collect(),
        cwd,
        input: b"",
        env: environment.child_env(),
    };
    run_spec(
        program,
        &spec,
        deadline.clone(),
        async move { crate::clock::sleep_until_monotonic(deadline.clock.as_ref(), deadline.at).await },
        logger,
        correlation,
    )
}

fn run_spec(
    program: &Path,
    spec: &ChildSpec<'_>,
    deadline: ComposeDeadline,
    expiry: impl Future<Output = ()> + Send + 'static,
    logger: &SharedCanonicalLog,
    correlation: &crate::RunCorrelation,
) -> Result<ComposeRunResult, ComposeHostError> {
    let (child_program, cwd, args, input, env) = (
        spec.program.to_owned(),
        spec.cwd.to_owned(),
        spec.args.clone(),
        spec.input.to_vec(),
        spec.env.clone(),
    );
    let (logger, correlation) = (logger.clone(), correlation.clone());
    let (send, receive) = tokio::sync::oneshot::channel();
    let task_deadline = deadline.clone();
    tokio::spawn(async move {
        // The task may have queued after the blocking feed checked admission.
        if task_deadline.clock.monotonic_now() >= task_deadline.at {
            let _ = send.send(None);
            return;
        }
        let spec = ChildSpec {
            program: &child_program,
            args,
            cwd: &cwd,
            input: &input,
            env,
        };
        let result = supervise_with_correlation(
            &spec,
            crate::MAX_HOOK_OUTPUT_BYTES,
            expiry,
            logger,
            correlation,
            true,
        )
        .await;
        let _ = send.send(Some(result));
    });
    let result = receive
        .blocking_recv()
        .map_err(|_| ComposeHostError::Spawn {
            program: program.display().to_string(),
            source: io::Error::other("CLI supervisor stopped before returning its result"),
        })?
        .ok_or(ComposeHostError::TimedOut)?;
    let (captured, output_error) = result.map_err(|error| {
        let message = match error {
            crate::CronError::HookFailed(message) => message,
            other => other.to_string(),
        };
        ComposeHostError::Spawn {
            program: program.display().to_string(),
            source: io::Error::other(message),
        }
    })?;
    finish_capture(program, deadline, captured, output_error)
}

fn finish_capture(
    program: &Path,
    deadline: ComposeDeadline,
    captured: crate::process::Captured,
    output_error: Option<io::Error>,
) -> Result<ComposeRunResult, ComposeHostError> {
    if captured.status.is_none() || deadline.clock.monotonic_now() >= deadline.at {
        return Err(ComposeHostError::TimedOut);
    }
    let read_error = output_error.or_else(|| {
        (captured.stdout.truncated || captured.stderr.truncated)
            .then(|| io::Error::other("CLI stream exceeded output cap"))
    });
    let output_error = |source| ComposeHostError::Output {
        program: program.display().to_string(),
        source,
    };
    // Preserve read failures through the private supervisor side channel.
    if let Some(error) = read_error {
        return Err(output_error(error));
    }
    let stdout = String::from_utf8(captured.stdout.bytes)
        .map_err(|error| output_error(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    let stderr = String::from_utf8(captured.stderr.bytes)
        .map_err(|error| output_error(io::Error::new(io::ErrorKind::InvalidData, error)))?;
    Ok(ComposeRunResult {
        stdout,
        stderr,
        exit_code: captured.status.and_then(|status| status.code()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Clock;

    fn controlled_deadline(offset: std::time::Duration) -> ComposeDeadline {
        let clock = Arc::new(crate::ManualClock::new(
            "2026-12-05T00:00:00Z".parse().unwrap(),
        ));
        let at = clock.monotonic_now() + offset;
        ComposeDeadline { clock, at }
    }
    #[cfg(unix)]
    #[test]
    fn cli_spawn_reap_measurement() {
        const WARMUPS: usize = 20;
        const RUNS: usize = 500;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("benchmark runtime");
        let samples = runtime.block_on(async {
            tokio::task::spawn_blocking(move || {
                let cwd = std::env::current_dir().expect("benchmark cwd");
                let logger = crate::noop_logger();
                let environment = crate::environment::EnvironmentSnapshot::default();
                let mut samples = Vec::with_capacity(RUNS);
                for index in 0..WARMUPS + RUNS {
                    let started = Instant::now();
                    let result = run_cli(
                        Path::new("/usr/bin/true"),
                        Some(&cwd),
                        &[],
                        ComposeDeadline {
                            clock: Arc::new(crate::SystemClock),
                            at: started + crate::ManualClock::HANG_GUARD,
                        },
                        &logger,
                        &environment,
                        &None,
                    )
                    .expect("real benchmark child");
                    let elapsed = started.elapsed().as_nanos();
                    assert_eq!(result.exit_code, Some(0));
                    assert!(result.stdout.is_empty());
                    assert!(result.stderr.is_empty());
                    if index >= WARMUPS {
                        samples.push(elapsed);
                    }
                }
                samples
            })
            .await
            .expect("benchmark blocking feed")
        });
        let mut ordered = samples.clone();
        ordered.sort_unstable();
        println!(
            "RUN_86WQ_BENCH {}",
            serde_json::json!({
                "runs": RUNS, "warmups": WARMUPS, "failed_runs": 0,
                "program": "/usr/bin/true", "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH, "median_ns": ordered[RUNS/2],
                "p95_ns": ordered[(RUNS*95).div_ceil(100)-1], "samples_ns": samples,
            })
        );
    }

    #[test]
    fn queued_request_rechecks_deadline_before_attempting_spawn() {
        let root = tempfile::tempdir().expect("fixture root");
        let program = root.path().join("missing-child");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let result = runtime.block_on(async move {
            tokio::task::spawn_blocking(move || {
                let spec = ChildSpec {
                    program: &program,
                    cwd: root.path(),
                    args: vec![],
                    input: b"",
                    env: crate::process::ChildEnv::Only {
                        keep: vec![],
                        set: vec![],
                    },
                };
                run_spec(
                    &program,
                    &spec,
                    controlled_deadline(std::time::Duration::ZERO),
                    std::future::pending(),
                    &crate::noop_logger(),
                    &None,
                )
            })
            .await
            .expect("blocking feed")
        });
        // Attempting to spawn the absent executable would produce HOST_SPAWN.
        assert!(matches!(result, Err(ComposeHostError::TimedOut)));
    }

    #[cfg(unix)]
    #[test]
    fn pipe_read_failure_remains_host_output() {
        use std::os::unix::process::ExitStatusExt;
        let captured = crate::process::Captured {
            status: Some(std::process::ExitStatus::from_raw(0)),
            stdout: crate::process::Capped::default(),
            stderr: crate::process::Capped::default(),
        };
        let error = finish_capture(
            Path::new("controlled-child"),
            controlled_deadline(std::time::Duration::from_secs(5)),
            captured,
            Some(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "controlled pipe failure",
            )),
        )
        .unwrap_err();
        assert_eq!(error.code(), "HOST_OUTPUT");
        let ComposeHostError::Output { source, .. } = error else {
            panic!("output failure");
        };
        assert_eq!(source.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(source.to_string(), "controlled pipe failure");
    }

    #[cfg(unix)]
    #[test]
    fn manual_clock_expiry_kills_pipe_holder_after_its_leader_exits() {
        use std::io::{Read, Write};
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::sync::{Arc, Mutex};
        struct Ready {
            socket: std::path::PathBuf,
            stream: Arc<Mutex<Option<UnixStream>>>,
            reader: Option<std::thread::JoinHandle<()>>,
        }
        impl Drop for Ready {
            fn drop(&mut self) {
                // Unblock accept even if spawning/connecting failed; EOF cancels its read.
                if let Ok(mut cancel) = UnixStream::connect(&self.socket) {
                    let _ = cancel.write_all(b"abort");
                }
                if let Some(reader) = self.reader.take() {
                    reader.join().expect("join readiness owner");
                }
            }
        }
        let root = tempfile::tempdir().expect("fixture root");
        let socket = root.path().join("ready.sock");
        let listener = UnixListener::bind(&socket).expect("readiness listener");
        let stream = Arc::new(Mutex::new(None));
        let held = Arc::clone(&stream);
        let (ready_send, ready_receive) = tokio::sync::oneshot::channel();
        let reader = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().expect("readiness connection");
            let mut ready = [0; 5];
            if connection.read_exact(&mut ready).is_ok() && &ready == b"ready" {
                *held.lock().expect("held stream") = Some(connection);
                let _ = ready_send.send(());
            }
        });
        let owner = Ready {
            socket: socket.clone(),
            stream,
            reader: Some(reader),
        };
        let program =
            crate::process::resolve_program(Path::new("python3")).expect("Python fixture");
        // The descendant's pipe EOF proves its leader exited before readiness.
        let body = "import os,pathlib,socket,sys
r,w=os.pipe()
if os.fork(): os._exit(0)
os.close(w)
assert os.read(r,1)==b''
os.close(r)
s=socket.socket(socket.AF_UNIX)
s.connect(sys.argv[1])
s.sendall(b'ready')
if s.recv(1)==b'x': pathlib.Path('finished').write_text('finished')
";
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let cwd = root.path().to_owned();
        let clock = Arc::new(crate::ManualClock::new(
            "2026-12-05T00:00:00Z".parse().unwrap(),
        ));
        let at = clock.monotonic_now() + std::time::Duration::from_secs(5);
        let child_clock = Arc::clone(&clock);
        let result = runtime.block_on(async {
            let child = tokio::task::spawn_blocking(move || {
                run_cli(
                    &program,
                    Some(&cwd),
                    &[
                        "-c".into(),
                        body.into(),
                        socket.to_string_lossy().into_owned(),
                    ],
                    ComposeDeadline {
                        clock: child_clock,
                        at,
                    },
                    &crate::noop_logger(),
                    &crate::environment::EnvironmentSnapshot::default(),
                    &None,
                )
            });
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, ready_receive)
                .await
                .expect("child readiness guard")
                .expect("child ready");
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, clock.wait_parks_above(0))
                .await
                .expect("expiry park guard");
            clock.advance(chrono::Duration::seconds(5));
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, child)
                .await
                .expect("child join guard")
                .expect("blocking feed")
        });
        assert!(matches!(result, Err(ComposeHostError::TimedOut)));
        let mut stream = owner
            .stream
            .lock()
            .expect("held stream")
            .take()
            .expect("leader exit and pipe-holder readiness precede expiry");
        let cancel = stream.try_clone().expect("EOF reader cancellation");
        runtime.block_on(async {
            let mut reader = tokio::task::spawn_blocking(move || stream.read(&mut [0; 1]));
            let result = tokio::time::timeout(crate::ManualClock::HANG_GUARD, &mut reader).await;
            if result.is_err() {
                let _ = cancel.shutdown(std::net::Shutdown::Both);
                let _ = reader.await;
                panic!("physical close hang guard");
            }
            assert_eq!(
                result
                    .unwrap()
                    .expect("EOF reader")
                    .expect("child connection closed"),
                0
            );
        });
        assert!(!root.path().join("finished").exists());
    }
}
