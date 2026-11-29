//! A pinned session replaces blocking process-group waits on every exit path.
use process_wrap::std::{ChildWrapper, CommandWrap, ProcessSession};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

const BRIDGE: &str = match option_env!("SC_CRON_TEST_UNIX_BRIDGE") {
    Some(path) => path,
    None => concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/hook_environment/owned_child_unix.py"
    ),
};
const CLEANUP: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);

struct Session {
    child: Box<dyn ChildWrapper>,
    cleanup_deadline: Option<Instant>,
    cleaned: bool,
}
impl Session {
    fn stop(&mut self) -> std::io::Result<()> {
        self.stop_with(inspect_session)
    }

    fn stop_with(
        &mut self,
        inspect: impl FnOnce(u32, Instant) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        if self.cleaned {
            return Ok(());
        }
        let deadline = *self
            .cleanup_deadline
            .get_or_insert_with(|| Instant::now() + CLEANUP);
        // An inspector gets only part of this one cleanup budget. A failed
        // inspector must still leave time to terminate and reap our launcher.
        let reserve = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(1));
        let inspection = inspect(self.child.id(), deadline - reserve);
        if let Err(error) = inspection {
            // The unreaped launcher pins its session/group identity here.
            // Inspection failure leaves descendant completion unconfirmed, so
            // retain that error even after the direct owner is physically reaped.
            let _ = self.child.start_kill();
            let _ = self.child.inner_mut().kill();
            return match self.reap(deadline) {
                Ok(()) => Err(error),
                Err(cleanup) => Err(std::io::Error::other(format!(
                    "{error}; launcher cleanup failed: {cleanup}"
                ))),
            };
        }
        self.reap(deadline)
    }

    fn reap(&mut self, deadline: Instant) -> std::io::Result<()> {
        loop {
            if self.child.inner_mut().try_wait()?.is_some() {
                // Never retry session signaling once this pinned identity has
                // been reaped, even when descendant inspection returned an error.
                self.cleaned = true;
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(std::io::Error::other("owned session leader did not reap"));
            }
            std::thread::park_timeout(POLL);
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn inspect_session(id: u32, deadline: Instant) -> std::io::Result<()> {
    inspect_session_with(id, deadline, false)
}

fn inspect_session_native(id: u32, deadline: Instant) -> std::io::Result<()> {
    inspect_session_with(id, deadline, true)
}

fn inspect_session_with(id: u32, deadline: Instant, native_only: bool) -> std::io::Result<()> {
    if Instant::now() >= deadline {
        return Err(std::io::Error::other(
            "owned session inspection deadline exhausted",
        ));
    }
    let mut inspector = Command::new(super::super::python_program());
    inspector.args([
        BRIDGE,
        if native_only { "stop-native" } else { "stop" },
        &id.to_string(),
    ]);
    inspect_command(&mut inspector, deadline)
}

fn inspect_command(inspector: &mut Command, deadline: Instant) -> std::io::Result<()> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let mut child = inspector
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?))
        .spawn()?;
    let status = bounded_wait(&mut child, deadline);
    if matches!(&status, Ok(result) if result.success()) {
        return Ok(());
    }
    let detail = match status {
        Ok(status) => format!("inspector exited with {status}"),
        Err(error) => format!("{error}"),
    };
    Err(std::io::Error::other(format!(
        "owned session inspection or descendant cleanup failed: {detail}; stdout: {}; stderr: {}",
        String::from_utf8_lossy(&read(&mut stdout)),
        String::from_utf8_lossy(&read(&mut stderr)),
    )))
}

fn bounded_wait(child: &mut Child, deadline: Instant) -> std::io::Result<ExitStatus> {
    bounded_wait_with(child, deadline, || false)
}

fn bounded_wait_with(
    child: &mut Child,
    deadline: Instant,
    expire: impl Fn() -> bool,
) -> std::io::Result<ExitStatus> {
    // Reserve part of the existing cleanup budget for physical reaping after
    // a failed inspector; expiry never releases a still-owned helper early.
    let reserve = deadline
        .saturating_duration_since(Instant::now())
        .min(Duration::from_secs(1));
    let work_deadline = deadline - reserve;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() >= work_deadline || expire() {
            break;
        }
        std::thread::park_timeout(POLL);
    }
    child.kill()?;
    loop {
        if child.try_wait()?.is_some() {
            return Err(std::io::Error::other(
                "owned session inspector exceeded cleanup deadline and was reaped",
            ));
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::other(
                "owned session inspector could not be reaped",
            ));
        }
        std::thread::park_timeout(POLL);
    }
}

fn read(file: &mut std::fs::File) -> Vec<u8> {
    file.seek(SeekFrom::Start(0)).expect("seek output");
    let mut data = Vec::new();
    file.take(1024 * 1024)
        .read_to_end(&mut data)
        .expect("read output");
    data
}

pub(super) fn output(
    command: &mut Command,
    timeout: Duration,
    expire: impl Fn() -> bool,
) -> Output {
    output_impl(command, timeout, expire, false)
}

// This hook changes only readiness observation; expiry and cleanup share the
// ordinary output path below. Its 300-second guard reports HANG, never expiry.
#[cfg(test)]
fn output_causal(command: &mut Command, expire: impl Fn() -> bool) -> Output {
    output_impl(command, CAUSAL_HANG_BACKSTOP, expire, true)
}

#[cfg(test)]
const CAUSAL_HANG_BACKSTOP: Duration = Duration::from_secs(300);

struct OutputOwner {
    session: Session,
    reader: Option<std::thread::JoinHandle<()>>,
    preflight_failure: bool,
    native_cleanup: bool,
    output: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

impl OutputOwner {
    fn finish(&mut self) -> std::io::Result<()> {
        let result = if self.preflight_failure {
            self.session.reap(Instant::now() + CLEANUP)
        } else if self.native_cleanup {
            self.session.stop_with(inspect_session_native)
        } else {
            self.session.stop()
        };
        if result.is_ok()
            && let Some(reader) = self.reader.take()
        {
            reader
                .join()
                .map_err(|_| std::io::Error::other("witness output reader panicked"))?;
        }
        result
    }
}

impl Drop for OutputOwner {
    fn drop(&mut self) {
        if !self.session.cleaned
            && let Err(error) = self.finish()
        {
            eprintln!(
                "witness cleanup failed: {error}; output: {}",
                String::from_utf8_lossy(&self.output.lock().expect("output lock"))
            );
        }
    }
}

fn output_impl(
    command: &mut Command,
    timeout: Duration,
    expire: impl Fn() -> bool,
    causal: bool,
) -> Output {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex, mpsc};

    let root = tempfile::tempdir().expect("owned session request");
    let request = root.path().join("request.json");
    let bytes = |value: &std::ffi::OsStr| value.as_bytes().to_vec();
    let config = serde_json::json!({
        "args": std::iter::once(command.get_program()).chain(command.get_args()).map(bytes).collect::<Vec<_>>(),
        "cwd": command.get_current_dir().map(|path| bytes(path.as_os_str())),
        "env": command.get_envs().map(|(key,value)| (bytes(key),value.map(bytes))).collect::<Vec<_>>(),
        "native_preflight": causal,
    });
    std::fs::write(&request, serde_json::to_vec(&config).expect("request JSON"))
        .expect("request file");
    let mut stdout = tempfile::tempfile().expect("stdout");
    let mut stderr = tempfile::tempfile().expect("stderr");
    let captured = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (events, receiver) = mpsc::channel::<Result<bool, String>>();
    let mut launcher = Command::new(super::super::python_program());
    launcher
        .args([BRIDGE, "launch"])
        .arg(&request)
        .stderr(Stdio::from(stderr.try_clone().expect("stderr clone")));
    let mut pipe_reader = None;
    if causal {
        // Session assignment occurs as part of spawn, before the launcher runs.
        std::fs::write(root.path().join("start"), b"start").expect("release launcher");
        let (reader, writer) = std::io::pipe().expect("witness pipe");
        pipe_reader = Some(reader);
        launcher.stdin(Stdio::piped()).stdout(Stdio::from(writer));
    } else {
        launcher
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout.try_clone().expect("stdout clone")));
    }
    let mut deadline = if causal {
        None
    } else {
        Some(Instant::now() + timeout)
    };
    let mut wrapped = CommandWrap::from(launcher);
    wrapped.wrap(ProcessSession);
    let session = Session {
        child: wrapped.spawn().expect("owned session"),
        cleanup_deadline: None,
        cleaned: false,
    };
    drop(wrapped);
    let mut owned = OutputOwner {
        session,
        reader: None,
        preflight_failure: false,
        native_cleanup: causal,
        output: Arc::clone(&captured),
    };
    if let Some(reader) = pipe_reader {
        let output = Arc::clone(&captured);
        owned.reader = Some(std::thread::spawn(move || {
            let mut source = BufReader::new(reader);
            loop {
                let mut line = Vec::new();
                match source.read_until(b'\n', &mut line) {
                    Ok(0) => {
                        let _ = events.send(Ok(false));
                        break;
                    }
                    Ok(_) => {
                        output.lock().expect("output lock").extend_from_slice(&line);
                        if line == b"SC_WITNESS_READY\n" {
                            let _ = events.send(Ok(true));
                        }
                        if line.starts_with(b"SC_WITNESS_STATUS ") {
                            let _ = events.send(Ok(false));
                        }
                    }
                    Err(error) => {
                        let _ = events.send(Err(error.to_string()));
                        break;
                    }
                }
            }
        }));
    }
    let mut diagnostic = String::new();
    let mut injected_expiry = false;
    let mut readiness_failed = false;
    if causal {
        match receiver.recv_timeout(CAUSAL_HANG_BACKSTOP) {
            Ok(Ok(true)) => {
                injected_expiry = expire();
                if !injected_expiry {
                    let input = (owned.session.child.inner_mut() as &mut dyn std::any::Any)
                        .downcast_mut::<Child>()
                        .expect("native launcher")
                        .stdin
                        .as_mut()
                        .expect("launcher stdin");
                    if let Err(error) = input.write_all(b"1") {
                        diagnostic = format!("release after readiness failed: {error}");
                        readiness_failed = true;
                    } else {
                        match receiver.recv_timeout(CAUSAL_HANG_BACKSTOP) {
                            Ok(Ok(false)) if root.path().join("status").exists() => {}
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                diagnostic = "HANG: completion backstop expired".into();
                                readiness_failed = true;
                            }
                            other => {
                                diagnostic = format!("EOF or failure before completion: {other:?}");
                                readiness_failed = true;
                            }
                        }
                    }
                }
                deadline = Some(Instant::now() + timeout);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                diagnostic = "HANG: readiness backstop expired".into();
                readiness_failed = true;
            }
            other => {
                diagnostic = format!("EOF or failure before causal readiness: {other:?}");
                readiness_failed = true;
                if let Ok(raw) = std::fs::read(root.path().join("status"))
                    && let Ok(status) = serde_json::from_slice::<serde_json::Value>(&raw)
                {
                    owned.preflight_failure = status["preflight_failure"] == true;
                }
            }
        }
    }
    let status = loop {
        if readiness_failed {
            break ExitStatus::from_raw(1 << 8);
        }
        if root.path().join("ready").exists() && !root.path().join("start").exists() {
            std::fs::write(root.path().join("start"), b"start").expect("release launcher");
        }
        if root.path().join("status").exists() {
            let result: serde_json::Value = serde_json::from_slice(
                &std::fs::read(root.path().join("status")).expect("status file"),
            )
            .expect("status JSON");
            let code = i32::try_from(result["returncode"].as_i64().expect("returncode"))
                .expect("returncode range");
            break ExitStatus::from_raw(if code >= 0 { code << 8 } else { -code });
        }
        if injected_expiry || (!causal && expire()) {
            break ExitStatus::from_raw(124 << 8);
        }
        if deadline.is_some_and(|until| Instant::now() >= until) {
            if causal {
                diagnostic = "HANG: completion backstop expired".into();
                break ExitStatus::from_raw(1 << 8);
            }
            break ExitStatus::from_raw(124 << 8);
        }
        std::thread::park_timeout(POLL);
    };
    let cleanup = owned.finish();
    let mut result = Output {
        status,
        stdout: if causal {
            captured.lock().expect("output lock").clone()
        } else {
            read(&mut stdout)
        },
        stderr: read(&mut stderr),
    };
    if !diagnostic.is_empty() {
        result.stderr.extend_from_slice(diagnostic.as_bytes());
        if causal {
            result.stderr.extend_from_slice(b"\ncaptured stdout:\n");
            result.stderr.extend_from_slice(&result.stdout);
        }
    }
    if let Err(error) = cleanup {
        result.status = ExitStatus::from_raw(1 << 8);
        result
            .stderr
            .extend_from_slice(format!("owned session cleanup failed: {error}\n").as_bytes());
    }
    result
}

#[cfg(test)]
#[path = "owned_child_unix_tests.rs"]
mod tests;
