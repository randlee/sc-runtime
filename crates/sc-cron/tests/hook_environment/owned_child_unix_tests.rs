//! Real cross-group descendants acknowledge readiness before release or expiry.
use super::*;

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
        Command::new(super::super::super::python_program())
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
    let mut inspect = Command::new("ps")
        .args(["-axo", "pid=,stat="])
        .stdout(Stdio::from(captured.try_clone().expect("inspection clone")))
        .stderr(Stdio::from(
            captured.try_clone().expect("inspection stderr clone"),
        ))
        .stdin(Stdio::null())
        .spawn()
        .expect("inspect processes");
    let result = bounded_wait(&mut inspect, Instant::now() + CLEANUP);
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

fn await_child_ready(owned: &mut Session) {
    let child = (owned.child.inner_mut() as &mut dyn std::any::Any)
        .downcast_mut::<std::process::Child>()
        .expect("native child");
    let mut stdout = child.stdout.take().expect("child readiness pipe");
    let mut stderr = child.stderr.take().expect("child stderr pipe");
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut signal = [0];
        let result = stdout.read_exact(&mut signal).map(|()| signal);
        let _ = sender.send(result);
    });
    let result = receiver.recv_timeout(CAUSAL_HANG_BACKSTOP);
    if !matches!(result, Ok(Ok([b'1']))) {
        let cleanup = owned.stop();
        let mut output = String::new();
        if cleanup.is_ok() {
            reader.join().expect("readiness reader");
            stderr
                .read_to_string(&mut output)
                .expect("read child stderr");
        }
        let kind = if matches!(result, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
            "HANG"
        } else {
            "EOF"
        };
        panic!("{kind} before child readiness: {result:?}; cleanup: {cleanup:?}; stderr: {output}");
    }
    reader.join().expect("readiness reader");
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
        child: wrapped.spawn().expect("inspector"),
        cleanup_deadline: None,
        cleaned: false,
    };
    await_child_ready(&mut owned);
    let deadline = Instant::now() + CLEANUP;
    owned.cleanup_deadline = Some(deadline);
    let inspector = (owned.child.inner_mut() as &mut dyn std::any::Any)
        .downcast_mut::<std::process::Child>()
        .expect("ProcessSession directly wraps the native inspector");
    let result = bounded_wait_with(inspector, deadline, || true);
    owned.cleaned = owned
        .child
        .inner_mut()
        .try_wait()
        .expect("observe inspector")
        .is_some();
    assert!(result.is_err(), "stalled inspector reported success");
    assert!(
        owned
            .child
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
    let result = output(&mut command, super::super::super::common::WAIT, || false);
    assert!(
        !result.status.success(),
        "preflight failure must refuse dispatch"
    );
    assert!(!launched.exists(), "uninspectable command was launched");
    assert!(String::from_utf8_lossy(&result.stderr).contains("session inspection unavailable"));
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
            child: wrapped.spawn().expect("owned launcher"),
            cleanup_deadline: None,
            cleaned: false,
        };
        await_child_ready(&mut owned);
        let failure = owned.stop_with(|_, _| Err(std::io::Error::other(failure)));
        let reaped_at_return = owned
            .child
            .inner_mut()
            .try_wait()
            .expect("observe physical launcher completion")
            .is_some();
        // Also own the deliberately broken implementation's failure path, so
        // the negative test cannot leak a child when its assertion fails.
        if !reaped_at_return {
            let _ = owned.child.inner_mut().kill();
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
