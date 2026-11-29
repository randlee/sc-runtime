//! Real cross-group descendants acknowledge readiness before release or expiry.
use super::*;

fn witness_python() -> std::path::PathBuf {
    let root = std::path::Path::new(BRIDGE)
        .ancestors()
        .nth(5)
        .expect("bridge repository root");
    let python = root.join(".sc-lint/venv/bin/python3");
    assert!(
        python.is_file(),
        "test Python is unavailable at {}; run just setup",
        python.display()
    );
    python
}

fn witness(mode: &str) {
    let root = tempfile::tempdir().expect("session witness");
    let path = root.path().join("target.py");
    std::fs::write(&path, r#"import json, os, pathlib, subprocess, sys, threading
root=pathlib.Path(sys.argv[1])
mode=sys.argv[2]
if mode == 'grandchild':
    print(os.getpid(), flush=True)
    threading.Event().wait()
if mode == 'child':
    grandchild=subprocess.Popen([sys.executable,__file__,str(root),'grandchild'],process_group=0,stdout=subprocess.PIPE,text=True)
    grandchild_pid=int(grandchild.stdout.readline())
    print(json.dumps([os.getpid(),grandchild_pid]), flush=True)
    threading.Event().wait()
child=subprocess.Popen([sys.executable,__file__,str(root),'child'],process_group=0,stdout=subprocess.PIPE,text=True)
pids=[os.getpid(),*json.loads(child.stdout.readline())]
(root/'pids').write_text(json.dumps(pids))
print('SC_WITNESS_READY', flush=True)
if os.read(0,1) != b'1': sys.exit(8)
sys.exit(7 if mode == 'failure' else 0)
"#).expect("target script");
    let mut command = if mode == "launch_failure" {
        Command::new(root.path().join("missing-executable"))
    } else {
        Command::new(witness_python())
    };
    command.arg(path).arg(root.path()).arg(mode);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        output_causal(&mut command, || {
            assert!(
                root.path().join("pids").exists(),
                "expiry check preceded readiness"
            );
            if mode == "panic" {
                panic!("injected caller assertion after readiness");
            }
            mode == "expiry"
        })
    }));
    if mode == "panic" {
        match result {
            Ok(output) => panic!(
                "expected injected caller assertion after readiness; caller returned {:?}; stderr: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            ),
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
                assert_eq!(message, Some("injected caller assertion after readiness"));
            }
        }
    } else {
        let output = result.expect("completed caller");
        if mode == "launch_failure" {
            assert!(!output.status.success());
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("owned command failed to start"),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(!root.path().join("pids").exists());
            return;
        }
        assert_eq!(
            output.status.code(),
            Some(match mode {
                "failure" => 7,
                "expiry" => 124,
                _ => 0,
            }),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_reclaimed(root.path());
}

fn assert_reclaimed(root: &std::path::Path) {
    let pids: Vec<u32> =
        serde_json::from_slice(&std::fs::read(root.join("pids")).expect("pids")).expect("pid JSON");
    // A regular file and nonblocking bounded wait prevent an observation pipe
    // from turning a failed cleanup into another hanging test.
    let mut captured = tempfile::tempfile().expect("inspection output");
    let inspect = Command::new("ps")
        .args(["-axo", "pid=,stat="])
        .stdout(Stdio::from(captured.try_clone().expect("inspection clone")))
        .stderr(Stdio::from(
            captured.try_clone().expect("inspection stderr clone"),
        ))
        .stdin(Stdio::null())
        .spawn()
        .expect("inspect processes");
    let result = bounded_wait(inspect, Instant::now() + CLEANUP);
    let bytes = read(&mut captured);
    let listing = String::from_utf8_lossy(&bytes);
    assert!(
        matches!(&result, Ok(status) if status.success()),
        "process inspection failed or expired: {result:?}; captured output: {listing}"
    );
    for line in listing.lines() {
        let mut fields = line.split_whitespace();
        let Some(pid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        if pids.contains(&pid) {
            assert!(
                fields.next().is_some_and(|state| state.starts_with('Z')),
                "live descendant survived physical cleanup: {line}"
            );
        }
    }
}

#[test]
fn causal_launch_failure_reports_captured_stderr() {
    witness("launch_failure");
}

#[test]
fn ordinary_output_waits_for_completion_event() {
    let mut command = Command::new("/bin/sh");
    command.args([
        "-c",
        "printf 'ordinary_outputSC_WITNESS_STATUS 123'; exit 7",
    ]);
    let result = output(&mut command, CAUSAL_HANG_BACKSTOP, || false);
    assert_eq!(
        result.status.code(),
        Some(7),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout, b"ordinary_outputSC_WITNESS_STATUS 123");
}

#[test]
fn ordinary_output_reports_launcher_eof() {
    let mut command = Command::new(super::super::super::python_program());
    command.args([
        "-c",
        "import os,signal,threading; print('target-ready', end='', flush=True); os.kill(os.getppid(), signal.SIGKILL); threading.Event().wait()",
    ]);
    let result = output(&mut command, CAUSAL_HANG_BACKSTOP, || false);
    assert!(
        !result.status.success(),
        "unexpected completion: {result:?}"
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("EOF"),
        "{result:?}"
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("target-ready"),
        "{result:?}"
    );
}

#[test]
fn ordinary_output_injected_expiry_follows_launch_event() {
    let mut command = Command::new(super::super::super::python_program());
    command.args(["-c", "import threading; threading.Event().wait()"]);
    let result = output(&mut command, CAUSAL_HANG_BACKSTOP, || true);
    assert_eq!(
        result.status.code(),
        Some(124),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn retained_writer_reports_injected_reader_expiry_with_output() {
    let (mut pipe, writer) = std::io::pipe().expect("pipe");
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).expect("read pipe");
        sender.send(()).expect("report EOF");
    });
    let captured = std::sync::Mutex::new(b"captured before EOF".to_vec());
    let failure = wait_reader_eof(&receiver, Duration::ZERO, &captured).expect_err("held writer");
    assert!(
        failure.to_string().contains("captured before EOF"),
        "{failure}"
    );
    drop(writer);
    wait_reader_eof(&receiver, CAUSAL_HANG_BACKSTOP, &captured).expect("EOF after release");
    reader.join().expect("reader exit");
}

#[test]
fn cleanup_failure_reports_original_command_result() {
    let result = Output {
        status: ExitStatus::from_raw(7 << 8),
        stdout: b"original stdout".to_vec(),
        stderr: b"original stderr".to_vec(),
    };
    let failure = std::panic::catch_unwind(|| {
        assert_cleanup_result(Err(std::io::Error::other("HANG during cleanup")), &result);
    })
    .expect_err("cleanup failure must fail the witness");
    let message = failure.downcast_ref::<String>().expect("failure message");
    assert!(message.contains("HANG during cleanup"), "{message}");
    assert!(message.contains("original stdout"), "{message}");
    assert!(message.contains("original stderr"), "{message}");
    assert!(message.contains("7"), "{message}");
}

#[test]
fn backstop_diagnostic_names_phase_and_duration() {
    let diagnostic = phase_failure(
        "completion",
        CAUSAL_HANG_BACKSTOP,
        &Err(std::sync::mpsc::RecvTimeoutError::Timeout),
    );
    assert!(diagnostic.contains("completion"), "{diagnostic}");
    assert!(diagnostic.contains("300s"), "{diagnostic}");
    assert!(diagnostic.contains("backstop expired"), "{diagnostic}");
}

#[test]
fn normal_completion_reclaims_ready_descendants_in_distinct_groups() {
    witness("success");
}
#[test]
fn failed_completion_reclaims_ready_descendants_in_distinct_groups() {
    witness("failure");
}
#[test]
fn causal_expiry_reclaims_ready_descendants_in_distinct_groups() {
    witness("expiry");
}

#[test]
fn caller_panic_reclaims_ready_descendants_in_distinct_groups() {
    witness("panic");
}

type StderrReader = (
    std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    std::sync::mpsc::Receiver<std::io::Result<()>>,
    std::thread::JoinHandle<()>,
);

fn stderr_reader<R: Read + Send + 'static>(mut stderr: R) -> StderrReader {
    let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let output = std::sync::Arc::clone(&captured);
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        let result = loop {
            match stderr.read(&mut buffer) {
                Ok(0) => break Ok(()),
                Ok(n) => output
                    .lock()
                    .expect("stderr lock")
                    .extend_from_slice(&buffer[..n]),
                Err(error) => break Err(error),
            }
        };
        let _ = sender.send(result);
    });
    (captured, receiver, reader)
}

fn await_child_ready(owned: &mut Session) {
    await_child_ready_with(owned, Session::stop)
}

fn await_child_ready_with(
    owned: &mut Session,
    cleanup_child: impl FnOnce(&mut Session) -> std::io::Result<()>,
) {
    let child = (owned.child_mut().inner_mut() as &mut dyn std::any::Any)
        .downcast_mut::<std::process::Child>()
        .expect("native child");
    let mut stdout = child.stdout.take().expect("child readiness pipe");
    let stderr = child.stderr.take().expect("child stderr pipe");
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut signal = [0];
        let result = stdout.read_exact(&mut signal).map(|()| signal);
        let _ = sender.send(result);
    });
    let (captured, stderr_receiver, stderr_reader) = stderr_reader(stderr);
    let result = receiver.recv_timeout(CAUSAL_HANG_BACKSTOP);
    if !matches!(result, Ok(Ok([b'1']))) {
        let cleanup = cleanup_child(owned);
        let mut stderr_error = String::new();
        if !matches!(result, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
            reader.join().expect("readiness reader");
        }
        match stderr_receiver.recv_timeout(CAUSAL_HANG_BACKSTOP) {
            Ok(Ok(())) => {
                stderr_reader.join().expect("stderr reader");
            }
            Ok(Err(error)) => {
                stderr_error = format!("read error: {error}");
                stderr_reader.join().expect("stderr reader");
            }
            Err(error) => stderr_error = format!("HANG or error reading stderr: {error}"),
        }
        let output = String::from_utf8_lossy(&captured.lock().expect("stderr lock")).into_owned();
        let kind = if matches!(result, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
            "HANG"
        } else {
            "EOF"
        };
        panic!(
            "{kind} before child readiness: {result:?}; cleanup: {cleanup:?}; stderr: {output}; {stderr_error}"
        );
    }
    reader.join().expect("readiness reader");
}

#[test]
fn early_exit_reports_stderr_even_if_session_cleanup_fails() {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "printf early_exit_stderr >&2; exit 7"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    let mut owned = Session {
        child: Some(wrapped.spawn().expect("early exit witness")),
        cleanup_deadline: None,
        cleaned: false,
    };
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        await_child_ready_with(&mut owned, |session| {
            let _ = session.child_mut().start_kill();
            session.reap(Instant::now() + CAUSAL_HANG_BACKSTOP)?;
            Err(std::io::Error::other("injected cleanup failure"))
        })
    }))
    .expect_err("early exit must fail readiness");
    let message = failure.downcast_ref::<String>().expect("failure message");
    assert!(message.contains("early_exit_stderr"), "{message}");
    assert!(message.contains("injected cleanup failure"), "{message}");
    assert!(owned.cleaned, "early exit was not reaped: {message}");
}

#[test]
fn stderr_reader_retains_partial_output_before_error_or_eof() {
    struct ControlledReader {
        first: bool,
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::mpsc::Receiver<()>,
    }
    impl Read for ControlledReader {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            if self.first {
                self.first = false;
                output[..7].copy_from_slice(b"partial");
                return Ok(7);
            }
            self.entered.send(()).expect("reader entered");
            self.release.recv().expect("release reader");
            Err(std::io::Error::other("injected read error"))
        }
    }
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let (captured, done, reader) = stderr_reader(ControlledReader {
        first: true,
        entered,
        release: gate,
    });
    ready
        .recv_timeout(CAUSAL_HANG_BACKSTOP)
        .expect("reader entered second read");
    assert!(matches!(
        done.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    assert_eq!(&*captured.lock().expect("stderr lock"), b"partial");
    release.send(()).expect("release");
    assert!(
        done.recv_timeout(CAUSAL_HANG_BACKSTOP)
            .expect("reader completed")
            .is_err()
    );
    reader.join().expect("reader joined");
    assert_eq!(&*captured.lock().expect("stderr lock"), b"partial");
}

#[test]
fn cleanup_control_uses_injected_clock_and_expiry() {
    let mut command = Command::new(super::super::super::python_program());
    command
        .args([
            "-c",
            "import os,threading; os.write(1,b'1'); threading.Event().wait()",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    let mut owned = Session {
        child: Some(wrapped.spawn().expect("controlled child")),
        cleanup_deadline: None,
        cleaned: false,
    };
    await_child_ready(&mut owned);
    let now = Instant::now();
    owned.cleanup_deadline = Some(now + CLEANUP);
    let result = owned.stop_with_control(
        |_, deadline| {
            assert_eq!(deadline, now + CLEANUP - Duration::from_secs(1));
            Ok(())
        },
        || now,
        || true,
    );
    assert!(
        result
            .expect_err("injected expiry")
            .to_string()
            .contains("HANG")
    );
    assert!(owned.cleaned, "injected expiry did not reap the child");
}

#[test]
fn expired_inspector_is_physically_reaped_before_error_returns() {
    let mut command = Command::new(super::super::super::python_program());
    command
        .args([
            "-c",
            "import os,threading; os.write(1,b\"1\"); threading.Event().wait()",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The owner, including assertion unwinding, controls this ready child's lifetime.
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    let mut owned = Session {
        child: Some(wrapped.spawn().expect("inspector")),
        cleanup_deadline: None,
        cleaned: false,
    };
    await_child_ready(&mut owned);
    let now = Instant::now();
    let deadline = now + CLEANUP;
    owned.cleanup_deadline = Some(deadline);
    let inspector = (owned.child_mut().inner_mut() as &mut dyn std::any::Any)
        .downcast_mut::<std::process::Child>()
        .expect("ProcessSession directly wraps the native inspector");
    let result = bounded_wait_with(inspector, deadline, || now, || true);
    owned.cleaned = owned
        .child_mut()
        .inner_mut()
        .try_wait()
        .expect("observe inspector")
        .is_some();
    assert!(result.is_err(), "stalled inspector reported success");
    assert!(
        owned
            .child_mut()
            .inner_mut()
            .try_wait()
            .expect("inspect actual exit")
            .is_some(),
        "deadline discarded an unreaped inspector"
    );
}

#[test]
fn failed_inspector_reports_captured_stdout_and_stderr() {
    let mut command = Command::new("/bin/sh");
    command.args([
        "-c",
        "printf inspector_stdout; printf inspector_stderr >&2; exit 7",
    ]);
    let error =
        inspect_command(&mut command, Instant::now() + CLEANUP).expect_err("inspector must fail");
    let message = error.to_string();
    assert!(message.contains("inspector_stdout"), "{message}");
    assert!(message.contains("inspector_stderr"), "{message}");
    assert!(message.contains("7"), "{message}");
}

#[test]
fn missing_session_inspection_refuses_before_actual_command_launch() {
    let root = tempfile::tempdir().expect("preflight witness");
    let launched = root.path().join("launched");
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "printf launched > \"$1\"", "inspection-witness"])
        .arg(&launched)
        .env("PATH", "");
    let result = output_impl(&mut command, CAUSAL_HANG_BACKSTOP, || false, true, false);
    assert!(
        !result.status.success(),
        "preflight failure must refuse dispatch: status {:?}; stderr {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        !launched.exists(),
        "uninspectable command was launched: status {:?}; stderr {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("session inspection unavailable"),
        "status {:?}; stderr {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn inspector_failure_reaps_pinned_launcher_before_returning_error() {
    for failure in ["spawn failed", "status failed", "nonzero status"] {
        // Only owner termination releases this launcher. An independent exit
        // timer could otherwise hide a missing reap after parent descheduling.
        let mut command = Command::new(super::super::super::python_program());
        command
            .args([
                "-c",
                "import os,threading; os.write(1,b\"1\"); threading.Event().wait()",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut wrapped = CommandWrap::from(command);
        wrapped.wrap(ProcessSession);
        let mut owned = Session {
            child: Some(wrapped.spawn().expect("owned launcher")),
            cleanup_deadline: None,
            cleaned: false,
        };
        await_child_ready(&mut owned);
        let failure = owned.stop_with(|_, _| Err(std::io::Error::other(failure)));
        let reaped_at_return = owned
            .child_mut()
            .inner_mut()
            .try_wait()
            .expect("observe physical launcher completion")
            .is_some();
        // Also own the deliberately broken implementation's failure path, so
        // the negative test cannot leak a child when its assertion fails.
        if !reaped_at_return {
            let _ = owned.child_mut().inner_mut().kill();
            owned
                .reap(owned.cleanup_deadline.expect("existing cleanup deadline"))
                .expect("negative witness physical cleanup");
        }
        assert!(failure.is_err(), "inspection failure was hidden");
        assert!(
            reaped_at_return,
            "inspection error released a live launcher"
        );
    }
}
