use sc_invoke::{
    Env, ErrorKind, InvokeError, Invoker, Invokers, Job, JobKind, ProcessInvoker, PythonInvoker,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
fn python() -> String {
    let out = std::process::Command::new("python3")
        .args(["-c", "import sys; print(sys.executable)"])
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn job(script: &str) -> Job {
    Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": [python(), "-c", script]}),
        timeout: Duration::from_secs(1800),
    }
}
struct Echo(&'static str);
#[async_trait::async_trait]
impl Invoker for Echo {
    fn kind(&self) -> JobKind {
        JobKind::new(self.0).unwrap()
    }
    fn validate(&self, spec: &Value) -> Result<(), InvokeError> {
        if spec.is_object() {
            Ok(())
        } else {
            Err(InvokeError {
                kind: ErrorKind::InvalidSpec,
                message: "object required".into(),
            })
        }
    }
    async fn invoke(
        &self,
        _: &Job,
        input: &Value,
        _: &Env,
        _: CancellationToken,
    ) -> Result<Vec<Value>, InvokeError> {
        Ok(vec![input.clone()])
    }
}
#[tokio::test]
async fn registry_runs_two_objects_and_rejects_duplicates_and_invalid_kinds() {
    let mut registry = Invokers::new();
    registry.register(Box::new(ProcessInvoker)).unwrap();
    registry.register(Box::new(Echo("echo"))).unwrap();
    assert_eq!(
        registry
            .register(Box::new(Echo("process")))
            .unwrap_err()
            .kind,
        ErrorKind::DuplicateKind
    );
    assert!(registry.get(&JobKind::new("missing").unwrap()).is_none());
    let job = job("print('{}')");
    assert_eq!(
        registry
            .get(&job.kind)
            .unwrap()
            .invoke(&job, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap(),
        vec![json!({})]
    );
    let echo = registry.get(&JobKind::new("echo").unwrap()).unwrap();
    assert_eq!(
        echo.invoke(
            &job,
            &json!({"echo": 1}),
            &Env::new(),
            CancellationToken::new()
        )
        .await
        .unwrap(),
        vec![json!({"echo": 1})]
    );
    assert!(echo.validate(&json!(null)).is_err());
    for kind in ["", "Upper", "x_y", &"x".repeat(33)] {
        assert!(JobKind::new(kind).is_err());
    }
    assert!(ProcessInvoker.validate(&json!({"argv": []})).is_err());
    // A relative argv[0] with a separator resolves differently per platform.
    for relative in ["bin/hook", "./hook", "../hook"] {
        assert_eq!(
            ProcessInvoker
                .validate(&json!({"argv": [relative]}))
                .unwrap_err()
                .kind,
            ErrorKind::InvalidSpec
        );
    }
}
#[tokio::test]
async fn json_input_output_and_bad_line_number() {
    let j = job(
        "import sys,json; x=json.load(sys.stdin); print(json.dumps(x)); print(); print('{\"second\":2}')",
    );
    assert_eq!(
        ProcessInvoker
            .invoke(
                &j,
                &json!({"first": 1}),
                &Env::new(),
                CancellationToken::new()
            )
            .await
            .unwrap(),
        vec![json!({"first": 1}), json!({"second": 2})]
    );
    let j = job("print(); print('oops')");
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { item: 2 }
    );
    let j = job("print('[]')");
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { item: 1 }
    );
}
#[tokio::test]
async fn environment_is_exact_and_arguments_are_literal_and_cwd_is_used() {
    let cwd = tempfile::tempdir().unwrap();
    let mut j = job(
        "import os,sys,json; print(json.dumps({'env':dict(os.environ),'arg':sys.argv[1],'cwd':os.getcwd()}))",
    );
    j.spec["argv"]
        .as_array_mut()
        .unwrap()
        .push(json!("$(echo hi)"));
    j.spec["cwd"] = json!(cwd.path());
    let env = Env::from([
        ("A".into(), "1".into()),
        ("PYTHONCOERCECLOCALE".into(), "0".into()),
        ("PYTHONUTF8".into(), "1".into()),
    ]);
    // macOS Python may initialize this variable itself; supply it explicitly
    // so the assertion still compares every key to the caller's entire map.
    #[cfg(target_os = "macos")]
    let env = {
        let mut env = env;
        let uid = std::process::Command::new("/usr/bin/id")
            .arg("-u")
            .output()
            .unwrap();
        let uid: u32 = String::from_utf8(uid.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        env.insert(
            "__CF_USER_TEXT_ENCODING".into(),
            format!("0x{uid:X}:0x0:0x0"),
        );
        env
    };
    let output = ProcessInvoker
        .invoke(&j, &json!(null), &env, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(output[0]["env"], serde_json::to_value(&env).unwrap());
    assert_eq!(output[0]["arg"], "$(echo hi)");
    assert_eq!(output[0]["cwd"], json!(cwd.path().canonicalize().unwrap()));
    assert!(output[0]["env"].get("HOME").is_none());
    let bad = Env::from([("A=B".into(), "bad".into())]);
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &bad, CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::InvalidSpec
    );
}
#[tokio::test]
async fn exits_messages_and_python_share_process_path() {
    let j = job("import sys; sys.stderr.write('bad'); sys.exit(3)");
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(
        error,
        InvokeError {
            kind: ErrorKind::Exited { code: Some(3) },
            message: "bad".into()
        }
    );
    let j = job("import sys; sys.stderr.write('€'*10000); sys.exit(4)");
    let error = ProcessInvoker
        .invoke(
            &j,
            &json!(null),
            &Env::from([("PYTHONUTF8".into(), "1".into())]),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(error.message.len() <= 4096);
    assert!(error.message.is_char_boundary(error.message.len()));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hook.py");
    std::fs::write(
        &path,
        "import sys,json\nprint(json.dumps(json.load(sys.stdin)))\n",
    )
    .unwrap();
    let mut j = Job {
        kind: JobKind::new("python").unwrap(),
        spec: json!({"script": path, "interpreter": python()}),
        timeout: Duration::from_secs(1800),
    };
    assert_eq!(
        PythonInvoker
            .invoke(
                &j,
                &json!({"python": 1}),
                &Env::new(),
                CancellationToken::new()
            )
            .await
            .unwrap(),
        vec![json!({"python": 1})]
    );
    std::fs::write(&path, "raise SystemExit(2)\n").unwrap();
    assert_eq!(
        PythonInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::Exited { code: Some(2) }
    );
    j.timeout = Duration::ZERO;
    assert_eq!(
        PythonInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::InvalidSpec
    );
    assert!(PythonInvoker.validate(&json!({"script": ""})).is_err());
}
#[tokio::test]
async fn spawn_and_pre_cancel_fail_without_successful_output() {
    let j = Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": ["/no/such/sc-invoke-program"]}),
        timeout: Duration::from_secs(1800),
    };
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::SpawnFailed
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        ProcessInvoker
            .invoke(&job("print('{}')"), &json!(null), &Env::new(), cancel)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::Cancelled
    );
}
// The child points its stdout and stderr at FIFOs the test reads, then forks;
// the grandchild inherits both. Each stream reaches EOF only once every holder
// has exited. Both processes then block reading a FIFO the test holds open.
#[cfg(unix)]
struct Tree {
    task: tokio::task::JoinHandle<Result<Vec<Value>, InvokeError>>,
    child: u32,
    streams: [std::thread::JoinHandle<()>; 2],
    _hold: std::fs::File,
    _dir: tempfile::TempDir,
}
#[cfg(unix)]
async fn running_tree(timeout: Duration, cancel: CancellationToken) -> Tree {
    use std::io::{BufRead, Read};
    let dir = tempfile::tempdir().unwrap();
    let fifo = |name: &str| {
        let path = dir.path().join(name);
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        path
    };
    let (out, err, hold) = (fifo("out"), fifo("err"), fifo("hold"));
    // Read-write open never blocks, so the test is a writer before the child reads.
    let hold_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&hold)
        .unwrap();
    let mut j = job(
        "import os,sys\nfor fd,path in ((1,sys.argv[1]),(2,sys.argv[2])):\n f=os.open(path,os.O_WRONLY); os.dup2(f,fd); os.close(f)\nh=os.open(sys.argv[3],os.O_RDONLY)\nr,w=os.pipe()\npid=os.fork()\nif pid == 0:\n os.close(r); os.write(w,b'R'); os.close(w); os.read(h,1)\nelse:\n os.close(w); assert os.read(r,1)==b'R'; os.close(r); os.write(1,f'{os.getpid()} {pid}\\n'.encode()); os.read(h,1)",
    );
    for path in [&out, &err, &hold] {
        j.spec["argv"].as_array_mut().unwrap().push(json!(path));
    }
    j.timeout = timeout;
    let task = tokio::spawn(async move {
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), cancel)
            .await
    });
    // Opening a FIFO for reading blocks until the child opens it for writing.
    let (ids, ready) = tokio::sync::oneshot::channel();
    let stdout = std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(std::fs::File::open(out).unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        ids.send(line).unwrap();
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
    });
    let stderr = std::thread::spawn(move || {
        let mut rest = Vec::new();
        std::fs::File::open(err)
            .unwrap()
            .read_to_end(&mut rest)
            .unwrap();
    });
    let line = ready.await.unwrap();
    let pids: Vec<u32> = line
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect();
    assert!(pids.len() == 2 && pids[0] > 0 && pids[1] > 0 && pids[0] != pids[1]);
    assert!(exists(pids[0]));
    Tree {
        task,
        child: pids[0],
        streams: [stdout, stderr],
        _hold: hold_file,
        _dir: dir,
    }
}
#[cfg(unix)]
fn exists(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}
// Both inherited streams reach EOF: the grandchild and the child have exited.
#[cfg(unix)]
async fn streams_closed(streams: [std::thread::JoinHandle<()>; 2]) {
    tokio::task::spawn_blocking(move || {
        for stream in streams {
            stream.join().unwrap();
        }
    })
    .await
    .unwrap();
}
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_and_future_drop_kill_a_ready_parent_and_grandchild() {
    let cancel = CancellationToken::new();
    let tree = running_tree(Duration::from_secs(1800), cancel.clone()).await;
    cancel.cancel();
    assert_eq!(
        tree.task.await.unwrap().unwrap_err().kind,
        ErrorKind::Cancelled
    );
    streams_closed(tree.streams).await;
    assert!(!exists(tree.child));

    let tree = running_tree(Duration::from_secs(1800), CancellationToken::new()).await;
    tree.task.abort();
    assert!(tree.task.await.unwrap_err().is_cancelled());
    streams_closed(tree.streams).await;
    // A dropped future leaves reaping to the runtime, which reaps orphaned
    // children when it handles SIGCHLD; each awaited exit delivers one.
    while exists(tree.child) {
        assert!(
            tokio::process::Command::new("true")
                .status()
                .await
                .unwrap()
                .success()
        );
    }
}
#[cfg(unix)]
#[tokio::test(flavor = "current_thread")]
async fn timeout_kills_a_ready_parent_and_grandchild() {
    // The paused clock moves only when the runtime is idle; the spinner keeps
    // it busy, so the 1 ms timeout cannot expire until the tree is ready.
    tokio::time::pause();
    let busy = CancellationToken::new();
    let spinner = tokio::spawn({
        let busy = busy.clone();
        async move {
            while !busy.is_cancelled() {
                tokio::task::yield_now().await;
            }
        }
    });
    let tree = running_tree(Duration::from_millis(1), CancellationToken::new()).await;
    tokio::time::advance(Duration::from_millis(1)).await;
    // Native reaping uses real time after the controlled 1 ms expiry.
    tokio::time::resume();
    busy.cancel();
    spinner.await.unwrap();
    assert_eq!(
        tree.task.await.unwrap().unwrap_err().kind,
        ErrorKind::TimedOut
    );
    streams_closed(tree.streams).await;
    assert!(!exists(tree.child));
}
#[cfg(unix)]
#[tokio::test]
async fn signal_exit_has_no_code() {
    let j = job("import os,signal; os.kill(os.getpid(),signal.SIGTERM)");
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::Exited { code: None }
    );
}

#[tokio::test]
async fn bounded_capture_drains_megabyte_streams_and_reports_incomplete_line() {
    let dir = tempfile::tempdir().unwrap();
    let witness = dir.path().join("finished");
    let mut j = job(
        "import sys; sys.stdout.write('x'*(1024*1024)); sys.stdout.flush(); open(sys.argv[1],'w').write('finished')",
    );
    j.spec["argv"].as_array_mut().unwrap().push(json!(witness));
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { item: 1 }
    );
    assert_eq!(std::fs::read_to_string(&witness).unwrap(), "finished");
    let j = job(
        "import sys; sys.stdout.write('{}\\n'+'x'*(1024*1024)); sys.stderr.write('e'*(1024*1024))",
    );
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { item: 2 }
    );
    let j = job("import sys; sys.stderr.write('e'*(1024*1024)); print('{}')");
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap(),
        vec![json!({})]
    );
    let j = job("import sys; sys.stderr.write('e'*(1024*1024)); sys.exit(3)");
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Exited { code: Some(3) });
    assert_eq!(error.message.len(), 4096);
    assert_eq!(sc_invoke::MAX_OUTPUT_BYTES, 65536);
}

#[tokio::test]
async fn isolated_daemon_environment() {
    if std::env::var_os("SC_INVOKE_ENV_FIXTURE").is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "isolated_daemon_environment", "--nocapture"])
            .env("SC_INVOKE_ENV_FIXTURE", "1")
            .env("SECRET", "x")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    assert_eq!(std::env::var("SECRET").unwrap(), "x");
    let j = job("import os,json; print(json.dumps(dict(os.environ)))");
    let env = Env::from([("A".into(), "1".into())]);
    let output = ProcessInvoker
        .invoke(&j, &json!(null), &env, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(output[0]["A"], "1");
    assert!(output[0].get("SECRET").is_none());
    assert!(output[0].get("HOME").is_none());
    assert!(output[0].get("SC_INVOKE_ENV_FIXTURE").is_none());
}

// A bare argv[0] is found on the daemon's PATH even though the child's
// environment is only the supplied Env; a bare name that is not on it fails
// to spawn. The test re-runs itself with PATH set to a fixture directory so
// the lookup sees only that directory.
#[cfg(unix)]
#[tokio::test]
async fn bare_program_name_uses_daemon_path_with_empty_env() {
    let Some(fixtures) = std::env::var_os("SC_INVOKE_PATH_FIXTURE") else {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let hook = dir.path().join("sc-invoke-fixture-hook");
        std::fs::write(&hook, "#!/bin/sh\necho '{\"fixture\":1}'\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "bare_program_name_uses_daemon_path_with_empty_env",
                "--nocapture",
            ])
            .env("SC_INVOKE_PATH_FIXTURE", dir.path())
            .env("PATH", dir.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    };
    assert_eq!(std::env::var_os("PATH").unwrap(), fixtures);
    let run = |name: &str| Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": [name]}),
        timeout: Duration::from_secs(1800),
    };
    assert_eq!(
        ProcessInvoker
            .invoke(
                &run("sc-invoke-fixture-hook"),
                &json!(null),
                &Env::new(),
                CancellationToken::new()
            )
            .await
            .unwrap(),
        vec![json!({"fixture": 1})]
    );
    assert_eq!(
        ProcessInvoker
            .invoke(
                &run("sc-invoke-missing-hook"),
                &json!(null),
                &Env::new(),
                CancellationToken::new()
            )
            .await
            .unwrap_err()
            .kind,
        ErrorKind::SpawnFailed
    );
}
