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

struct Session {
    child: Option<Box<dyn ChildWrapper>>,
    cleanup_deadline: Option<Instant>,
    cleaned: bool,
}
impl Session {
    fn child_mut(&mut self) -> &mut Box<dyn ChildWrapper> {
        self.child.as_mut().expect("owned child")
    }
    fn stop(&mut self) -> std::io::Result<()> {
        self.stop_with(inspect_session)
    }

    fn stop_with(
        &mut self,
        inspect: impl FnOnce(u32, Instant) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        self.stop_with_control(inspect, Instant::now, || false)
    }

    fn stop_with_control(
        &mut self,
        inspect: impl FnOnce(u32, Instant) -> std::io::Result<()>,
        now: impl Fn() -> Instant + Copy,
        expire: impl Fn() -> bool + Copy,
    ) -> std::io::Result<()> {
        if self.cleaned {
            return Ok(());
        }
        if self.child.is_none() {
            return Err(std::io::Error::other(
                "owned session leader is still held by its waiter",
            ));
        }
        let deadline = *self
            .cleanup_deadline
            .get_or_insert_with(|| now() + CAUSAL_HANG_BACKSTOP);
        // An inspector gets only part of this one cleanup budget. A failed
        // inspector must still leave time to terminate and reap our launcher.
        let reserve = deadline
            .saturating_duration_since(now())
            .min(Duration::from_secs(1));
        let inspection = inspect(self.child_mut().id(), deadline - reserve);
        if let Err(error) = inspection {
            // The unreaped launcher pins its session/group identity here.
            // Inspection failure leaves descendant completion unconfirmed, so
            // retain that error even after the direct owner is physically reaped.
            let _ = self.child_mut().start_kill();
            return match self.reap_with_control(deadline, now, expire) {
                Ok(()) => Err(error),
                Err(cleanup) => Err(std::io::Error::other(format!(
                    "{error}; launcher cleanup failed: {cleanup}"
                ))),
            };
        }
        self.reap_with_control(deadline, now, expire)
    }

    fn reap(&mut self, deadline: Instant) -> std::io::Result<()> {
        self.reap_with_control(deadline, Instant::now, || false)
    }

    fn reap_with_control(
        &mut self,
        deadline: Instant,
        now: impl Fn() -> Instant,
        expire: impl Fn() -> bool,
    ) -> std::io::Result<()> {
        let mut child = self.child.take().expect("owned child");
        let pid = child.id();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = child.inner_mut().wait();
            let _ = sender.send((child, result));
        });
        let event = if expire() || now() >= deadline {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        } else {
            receiver.recv_timeout(deadline.saturating_duration_since(now()))
        };
        let (child, result) = match event {
            Ok(value) => value,
            Err(error) => {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(pid as i32),
                    nix::sys::signal::Signal::SIGKILL,
                );
                let received = receiver.recv_timeout(CAUSAL_HANG_BACKSTOP);
                if let Ok((child, result)) = received {
                    self.child = Some(child);
                    self.cleaned = result.is_ok();
                }
                return Err(std::io::Error::other(format!(
                    "HANG waiting for owned session leader: {error}"
                )));
            }
        };
        self.child = Some(child);
        result?;
        self.cleaned = true;
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn inspect_session(id: u32, deadline: Instant) -> std::io::Result<()> {
    inspect_session_with(id, deadline, "stop-event")
}

fn inspect_session_native(id: u32, deadline: Instant) -> std::io::Result<()> {
    inspect_session_with(id, deadline, "stop-event")
}

fn inspect_session_dead(id: u32, deadline: Instant) -> std::io::Result<()> {
    inspect_session_with(id, deadline, "stop-dead")
}

fn inspect_session_with(id: u32, deadline: Instant, mode: &str) -> std::io::Result<()> {
    if Instant::now() >= deadline {
        return Err(std::io::Error::other(
            "owned session inspection deadline exhausted",
        ));
    }
    let mut inspector = Command::new(super::super::python_program());
    inspector.args([BRIDGE, mode, &id.to_string()]);
    inspect_command(&mut inspector, deadline)
}

fn inspect_command(inspector: &mut Command, deadline: Instant) -> std::io::Result<()> {
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let child = inspector
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?))
        .spawn()?;
    let status = bounded_wait(child, deadline);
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

fn bounded_wait(mut child: Child, _deadline: Instant) -> std::io::Result<ExitStatus> {
    let pid = child.id();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(child.wait());
    });
    match receiver.recv_timeout(CAUSAL_HANG_BACKSTOP) {
        Ok(result) => result,
        Err(error) => {
            let _ = nix::sys::signal::kill(
                nix::unistd::Pid::from_raw(pid as i32),
                nix::sys::signal::Signal::SIGTERM,
            );
            let mut reaped = receiver.recv_timeout(CAUSAL_HANG_BACKSTOP);
            if reaped.is_err() {
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(pid as i32),
                    nix::sys::signal::Signal::SIGKILL,
                );
                reaped = receiver.recv_timeout(CAUSAL_HANG_BACKSTOP);
            }
            Err(std::io::Error::other(format!(
                "HANG waiting for inspector: {error}; reap: {reaped:?}"
            )))
        }
    }
}

#[cfg(test)]
fn bounded_wait_with(
    child: &mut Child,
    deadline: Instant,
    now: impl Fn() -> Instant,
    expire: impl Fn() -> bool,
) -> std::io::Result<ExitStatus> {
    if expire() || now() >= deadline {
        child.kill()?;
        child.wait()?;
        return Err(std::io::Error::other(
            "owned session inspector exceeded injected deadline and was reaped",
        ));
    }
    child.wait()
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
    output_impl(command, timeout, expire, false, true)
}

// This hook changes only readiness observation; expiry and cleanup share the
// ordinary output path below. Its 300-second guard reports HANG, never expiry.
#[cfg(test)]
fn output_causal(command: &mut Command, expire: impl Fn() -> bool) -> Output {
    output_impl(command, CAUSAL_HANG_BACKSTOP, expire, true, true)
}

#[cfg(test)]
const CAUSAL_HANG_BACKSTOP: Duration = Duration::from_secs(300);

struct OutputOwner {
    session: Session,
    reader: Option<std::thread::JoinHandle<()>>,
    reader_done: Option<std::sync::mpsc::Receiver<()>>,
    control_reader: Option<std::thread::JoinHandle<()>>,
    control_done: Option<std::sync::mpsc::Receiver<()>>,
    preflight_failure: bool,
    launcher_eof: bool,
    native_cleanup: bool,
    output: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

#[derive(Debug)]
enum WitnessEvent {
    LaunchReady,
    Ready,
    Status,
    Eof,
    LauncherEof,
    ReadFailed(String),
}

fn event_diagnostic(event: &Result<WitnessEvent, std::sync::mpsc::RecvTimeoutError>) -> String {
    match event {
        Ok(WitnessEvent::ReadFailed(message)) => format!("reader failed: {message}"),
        other => format!("{other:?}"),
    }
}

fn phase_failure(
    phase: &str,
    guard: Duration,
    event: &Result<WitnessEvent, std::sync::mpsc::RecvTimeoutError>,
) -> String {
    if matches!(event, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
        format!("HANG: {phase} backstop expired after {guard:?}")
    } else {
        format!("EOF or failure during {phase}: {}", event_diagnostic(event))
    }
}

fn wait_reader_eof(
    done: &std::sync::mpsc::Receiver<()>,
    guard: Duration,
    output: &std::sync::Mutex<Vec<u8>>,
) -> std::io::Result<()> {
    done.recv_timeout(guard).map_err(|error| {
        std::io::Error::other(format!(
            "HANG or failure awaiting witness output EOF: {error}; captured output: {}",
            String::from_utf8_lossy(&output.lock().expect("output lock"))
        ))
    })
}

impl OutputOwner {
    fn finish(&mut self) -> std::io::Result<()> {
        let result = if self.preflight_failure {
            self.session.reap(Instant::now() + CAUSAL_HANG_BACKSTOP)
        } else if self.launcher_eof {
            self.session.stop_with(inspect_session_dead)
        } else if self.native_cleanup {
            self.session.stop_with(inspect_session_native)
        } else {
            self.session.stop()
        };
        if self.session.cleaned
            && let Some(done) = self.reader_done.take()
        {
            wait_reader_eof(&done, CAUSAL_HANG_BACKSTOP, &self.output)?;
            if let Some(reader) = self.reader.take() {
                reader
                    .join()
                    .map_err(|_| std::io::Error::other("witness output reader panicked"))?;
            }
        }
        if self.session.cleaned
            && let Some(done) = self.control_done.take()
        {
            wait_reader_eof(&done, CAUSAL_HANG_BACKSTOP, &self.output)?;
            if let Some(reader) = self.control_reader.take() {
                reader
                    .join()
                    .map_err(|_| std::io::Error::other("launcher control reader panicked"))?;
            }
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

fn assert_cleanup_result(cleanup: std::io::Result<()>, result: &Output) {
    if let Err(error) = cleanup {
        panic!(
            "owned session cleanup failed: {error}; command status: {:?}; stdout: {}; stderr: {}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

fn output_impl(
    command: &mut Command,
    _timeout: Duration,
    expire: impl Fn() -> bool,
    causal: bool,
    native_preflight: bool,
) -> Output {
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex, mpsc};

    let root = tempfile::tempdir().expect("owned session request");
    let request = root.path().join("request.json");
    let stderr_path = root.path().join("stderr");
    let mut stderr = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&stderr_path)
        .expect("stderr");
    let bytes = |value: &std::ffi::OsStr| value.as_bytes().to_vec();
    let config = serde_json::json!({
        "args": std::iter::once(command.get_program()).chain(command.get_args()).map(bytes).collect::<Vec<_>>(),
        "cwd": command.get_current_dir().map(|path| bytes(path.as_os_str())),
        "env": command.get_envs().map(|(key,value)| (bytes(key),value.map(bytes))).collect::<Vec<_>>(),
        "native_preflight": native_preflight,
        "inject_preflight_failure": !native_preflight,
        "stderr_path": stderr_path,
    });
    std::fs::write(&request, serde_json::to_vec(&config).expect("request JSON"))
        .expect("request file");
    let captured = Arc::new(Mutex::new(Vec::<u8>::new()));
    let control_output = Arc::new(Mutex::new(Vec::<u8>::new()));
    let (events, receiver) = mpsc::channel::<WitnessEvent>();
    let mut launcher = Command::new(super::super::python_program());
    launcher
        .args([BRIDGE, "launch"])
        .arg(&request)
        .stderr(Stdio::piped());
    let (pipe_reader, writer) = std::io::pipe().expect("witness pipe");
    launcher
        .stdin(if causal {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::from(writer));
    let mut wrapped = CommandWrap::from(launcher);
    wrapped.wrap(ProcessSession);
    let session = Session {
        child: Some(wrapped.spawn().expect("owned session")),
        cleanup_deadline: None,
        cleaned: false,
    };
    drop(wrapped);
    let mut owned = OutputOwner {
        session,
        reader: None,
        reader_done: None,
        control_reader: None,
        control_done: None,
        preflight_failure: false,
        launcher_eof: false,
        native_cleanup: causal,
        output: Arc::clone(&captured),
    };
    {
        let control = (owned.session.child_mut().inner_mut() as &mut dyn std::any::Any)
            .downcast_mut::<Child>()
            .expect("native launcher")
            .stderr
            .take()
            .expect("launcher control pipe");
        let (done_sender, done_receiver) = mpsc::channel();
        let events = events.clone();
        let control_output = Arc::clone(&control_output);
        owned.control_done = Some(done_receiver);
        owned.control_reader = Some(std::thread::spawn(move || {
            let mut source = BufReader::new(control);
            loop {
                let mut line = Vec::new();
                match source.read_until(b'\n', &mut line) {
                    Ok(0) => {
                        let _ = events.send(WitnessEvent::LauncherEof);
                        break;
                    }
                    Ok(_) if line == b"SC_LAUNCH_READY\n" => {
                        let _ = events.send(WitnessEvent::LaunchReady);
                    }
                    Ok(_) if line.starts_with(b"SC_WITNESS_STATUS ") => {
                        let _ = events.send(WitnessEvent::Status);
                    }
                    Ok(_) => control_output
                        .lock()
                        .expect("control output lock")
                        .extend_from_slice(&line),
                    Err(error) => {
                        let _ = events.send(WitnessEvent::ReadFailed(error.to_string()));
                        break;
                    }
                }
            }
            let _ = done_sender.send(());
        }));
    }
    {
        let reader = pipe_reader;
        let output = Arc::clone(&captured);
        let (done_sender, done_receiver) = mpsc::channel();
        owned.reader_done = Some(done_receiver);
        owned.reader = Some(std::thread::spawn(move || {
            let mut source = reader;
            let mut buffer = [0; 4096];
            let mut readiness_sent = false;
            loop {
                match source.read(&mut buffer) {
                    Ok(0) => {
                        let _ = events.send(WitnessEvent::Eof);
                        break;
                    }
                    Ok(count) => {
                        let mut captured = output.lock().expect("output lock");
                        captured.extend_from_slice(&buffer[..count]);
                        if causal
                            && !readiness_sent
                            && captured
                                .windows(b"SC_WITNESS_READY\n".len())
                                .any(|window| window == b"SC_WITNESS_READY\n")
                        {
                            readiness_sent = true;
                            let _ = events.send(WitnessEvent::Ready);
                        }
                    }
                    Err(error) => {
                        let _ = events.send(WitnessEvent::ReadFailed(error.to_string()));
                        break;
                    }
                }
            }
            let _ = done_sender.send(());
        }));
    }
    let guard = CAUSAL_HANG_BACKSTOP;
    let mut diagnostic = String::new();
    let mut ready_seen = false;
    let event = loop {
        match receiver.recv_timeout(guard) {
            Ok(WitnessEvent::Ready) => ready_seen = true,
            other => break other,
        }
    };
    let mut started = matches!(event, Ok(WitnessEvent::LaunchReady));
    if !started {
        owned.launcher_eof = matches!(event, Ok(WitnessEvent::Eof | WitnessEvent::LauncherEof));
        diagnostic = phase_failure("launcher readiness", guard, &event);
        if let Ok(raw) = std::fs::read(root.path().join("status"))
            && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&raw)
        {
            owned.preflight_failure = value["preflight_failure"] == true;
        }
    }
    let mut expired = false;
    if started && causal {
        let event = if ready_seen {
            Ok(WitnessEvent::Ready)
        } else {
            receiver.recv_timeout(guard)
        };
        if matches!(event, Ok(WitnessEvent::Ready)) {
            expired = expire();
            if !expired {
                let input = (owned.session.child_mut().inner_mut() as &mut dyn std::any::Any)
                    .downcast_mut::<Child>()
                    .expect("native launcher")
                    .stdin
                    .as_mut()
                    .expect("launcher stdin");
                if let Err(error) = input.write_all(b"1") {
                    diagnostic = format!("release after readiness failed: {error}");
                    started = false;
                }
            }
        } else {
            owned.launcher_eof = matches!(event, Ok(WitnessEvent::Eof | WitnessEvent::LauncherEof));
            diagnostic = phase_failure("causal readiness", guard, &event);
            started = false;
        }
    } else if started {
        expired = expire();
    }
    let status = if expired {
        ExitStatus::from_raw(124 << 8)
    } else if started {
        match receiver.recv_timeout(guard) {
            Ok(WitnessEvent::Status) => {
                let result: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(root.path().join("status")).expect("status file"),
                )
                .expect("status JSON");
                let code = i32::try_from(result["returncode"].as_i64().expect("returncode"))
                    .expect("returncode range");
                ExitStatus::from_raw(if code >= 0 { code << 8 } else { -code })
            }
            other => {
                owned.launcher_eof =
                    matches!(other, Ok(WitnessEvent::Eof | WitnessEvent::LauncherEof));
                diagnostic = phase_failure("completion", guard, &other);
                ExitStatus::from_raw(1 << 8)
            }
        }
    } else {
        ExitStatus::from_raw(1 << 8)
    };
    let cleanup = owned.finish();
    let mut result = Output {
        status,
        stdout: captured.lock().expect("output lock").clone(),
        stderr: read(&mut stderr),
    };
    result
        .stderr
        .extend_from_slice(&control_output.lock().expect("control output lock"));
    if !diagnostic.is_empty() {
        result.stderr.extend_from_slice(diagnostic.as_bytes());
        result.stderr.extend_from_slice(b"\ncaptured stdout:\n");
        result.stderr.extend_from_slice(&result.stdout);
    }
    assert_cleanup_result(cleanup, &result);
    result
}

#[cfg(test)]
#[path = "owned_child_unix_tests.rs"]
mod tests;
