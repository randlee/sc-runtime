//! Both opt-in Monty CLI adapters use the common child supervisor.
//!
//! The blocking feed waits on a oneshot result from an asynchronous supervisor
//! task, which owns pipe I/O and group/job cleanup under the row deadline.

use crate::monty_compose_common::ComposeHostError;
use crate::process::{ChildSpec, supervise_with_correlation};
use sc_command::observability::SharedCanonicalLog;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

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
    (deadline, clock): (Instant, Arc<dyn crate::Clock>),
    logger: &SharedCanonicalLog,
    environment: &crate::environment::EnvironmentSnapshot,
    correlation: &crate::worker::RunCorrelation,
) -> Result<ComposeRunResult, ComposeHostError> {
    if clock.monotonic_now() >= deadline {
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
    let timer_clock = Arc::clone(&clock);
    run_spec(
        program,
        &spec,
        (deadline, clock),
        async move {
            crate::clock::sleep_until_monotonic(timer_clock.as_ref(), deadline).await;
        },
        logger,
        correlation,
    )
}

fn run_spec(
    program: &Path,
    spec: &ChildSpec<'_>,
    (deadline, clock): (Instant, Arc<dyn crate::Clock>),
    expiry: impl Future<Output = ()> + Send + 'static,
    logger: &SharedCanonicalLog,
    correlation: &crate::worker::RunCorrelation,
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
    let task_clock = Arc::clone(&clock);
    tokio::spawn(async move {
        // The task may have queued after the blocking feed checked admission.
        if task_clock.monotonic_now() >= deadline {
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
    finish_capture(program, (deadline, clock.as_ref()), captured, output_error)
}

fn finish_capture(
    program: &Path,
    (deadline, clock): (Instant, &dyn crate::Clock),
    captured: crate::process::Captured,
    output_error: Option<io::Error>,
) -> Result<ComposeRunResult, ComposeHostError> {
    if captured.status.is_none() || clock.monotonic_now() >= deadline {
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
                        (
                            started + crate::ManualClock::HANG_GUARD,
                            Arc::new(crate::SystemClock),
                        ),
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
                    (Instant::now(), Arc::new(crate::SystemClock)),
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
            (
                Instant::now() + crate::ManualClock::HANG_GUARD,
                &crate::SystemClock,
            ),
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
    fn controlled_expiry_kills_pipe_holder_after_its_leader_exits() {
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
        let (expire, expired) = tokio::sync::oneshot::channel();
        let reader = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().expect("readiness connection");
            let mut ready = [0; 5];
            if connection.read_exact(&mut ready).is_ok() && &ready == b"ready" {
                *held.lock().expect("held stream") = Some(connection);
                let _ = expire.send(());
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
        let result = runtime.block_on(async {
            tokio::task::spawn_blocking(move || {
                let spec = ChildSpec {
                    program: &program,
                    args: vec!["-c".into(), body.into(), socket.into_os_string()],
                    cwd: &cwd,
                    input: b"",
                    env: crate::process::ChildEnv::Only {
                        keep: vec![],
                        set: vec![],
                    },
                };
                run_spec(
                    &program,
                    &spec,
                    (
                        Instant::now() + crate::ManualClock::HANG_GUARD,
                        Arc::new(crate::SystemClock),
                    ),
                    async {
                        let _ = tokio::time::timeout(crate::ManualClock::HANG_GUARD, expired).await;
                    },
                    &crate::noop_logger(),
                    &None,
                )
            })
            .await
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
