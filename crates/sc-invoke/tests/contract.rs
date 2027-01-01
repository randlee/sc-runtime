//! Invocation contracts. [REQ-INV-0001, REQ-INV-0002, REQ-INV-0003, REQ-INV-0006, REQ-INV-0007, REQ-INV-0011]
use sc_invoke::{
    Env, InvokeError, Invoker, Invokers, Job, JobKind, ProcessInvoker, PythonInvoker, codes,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
fn python() -> String {
    let environment = hexide_testing::declared_env(&["PATH", "SYSTEMROOT"]);
    let mut command = hexide_testing::child("python3", &environment);
    command.args(["-c", "import sys; print(sys.executable)"]);
    let out = hexide_testing::output_guarded(command, &"python interpreter discovery");
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn job(script: &str) -> Job {
    Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": [python(), "-c", script]}),
        timeout: hexide_testing::HANG_GUARD,
    }
}
struct Echo(&'static str);
#[async_trait::async_trait]
impl Invoker for Echo {
    fn kind(&self) -> JobKind {
        JobKind::new(self.0).unwrap()
    }
    fn validate(&self, spec: &Value) -> Result<(), sc_error::Error> {
        if spec.is_object() {
            Ok(())
        } else {
            Err(codes::invalid_spec("object required"))
        }
    }
    async fn invoke(
        &self,
        _: &Job,
        input: &Value,
        _: &Env,
        _: CancellationToken,
    ) -> Result<Vec<Value>, sc_error::Error> {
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
            .code(),
        codes::DUPLICATE_KIND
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
                .code(),
            codes::INVALID_SPEC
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
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(
        InvokeError::of(&error),
        Some(InvokeError::BadOutput {
            item: 2,
            detail: "stdout line must be a JSON object"
        })
    );
    let j = job("print('[]')");
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(
        InvokeError::of(&error),
        Some(InvokeError::BadOutput {
            item: 1,
            detail: "stdout line must be a JSON object"
        })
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
        let mut command = hexide_testing::child("/usr/bin/id", &Default::default());
        command.arg("-u");
        let uid = hexide_testing::output_guarded(command, &"user id");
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
            .code(),
        codes::INVALID_SPEC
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
        InvokeError::of(&error),
        Some(InvokeError::Exited {
            code: 3,
            stderr: "bad"
        })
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
    assert!(error.message().len() <= 4096);
    assert!(error.message().is_char_boundary(error.message().len()));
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
        timeout: hexide_testing::HANG_GUARD,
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
            .code(),
        codes::EXITED
    );
    j.timeout = Duration::ZERO;
    assert_eq!(
        PythonInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .code(),
        codes::INVALID_SPEC
    );
    assert!(PythonInvoker.validate(&json!({"script": ""})).is_err());
}
#[tokio::test]
async fn spawn_and_pre_cancel_fail_without_successful_output() {
    let j = Job {
        kind: JobKind::new("process").unwrap(),
        spec: json!({"argv": ["/no/such/sc-invoke-program"]}),
        timeout: hexide_testing::HANG_GUARD,
    };
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .code(),
        codes::SPAWN_FAILED
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        ProcessInvoker
            .invoke(&job("print('{}')"), &json!(null), &Env::new(), cancel)
            .await
            .unwrap_err()
            .code(),
        codes::CANCELLED
    );
}
// The child points its stdout and stderr at FIFOs the test reads, then forks;
// the grandchild inherits both. Each stream reaches EOF only once every holder
// has exited. Both processes then block reading a FIFO the test holds open.
#[cfg(unix)]
struct Tree {
    task: tokio::task::JoinHandle<Result<Vec<Value>, sc_error::Error>>,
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
        let environment = hexide_testing::declared_env(&["PATH"]);
        let mut command = hexide_testing::child("mkfifo", &environment);
        command.arg(&path);
        assert!(
            hexide_testing::output_guarded(command, &"create FIFO")
                .status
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
    let environment = hexide_testing::declared_env(&["PATH"]);
    let mut command = hexide_testing::child("kill", &environment);
    command.args(["-0", &pid.to_string()]);
    hexide_testing::output_guarded(command, &"process existence")
        .status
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
    let _guard = hexide_testing::HangGuard::new();
    let cancel = CancellationToken::new();
    let tree = running_tree(hexide_testing::HANG_GUARD, cancel.clone()).await;
    cancel.cancel();
    assert_eq!(
        tree.task.await.unwrap().unwrap_err().code(),
        codes::CANCELLED
    );
    streams_closed(tree.streams).await;
    assert!(!exists(tree.child));

    let tree = running_tree(hexide_testing::HANG_GUARD, CancellationToken::new()).await;
    tree.task.abort();
    assert!(tree.task.await.unwrap_err().is_cancelled());
    streams_closed(tree.streams).await;
}
#[cfg(unix)]
#[tokio::test]
async fn signal_exit_has_no_code() {
    let j = job("import os,signal; os.kill(os.getpid(),signal.SIGTERM)");
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        InvokeError::of(&error),
        Some(InvokeError::Killed { .. })
    ));
    assert_eq!(error.code(), codes::KILLED);
    let document: Value = serde_json::from_str(&error.to_json()).unwrap();
    assert!(document["details"].get("code").is_none());
}

#[tokio::test]
async fn bounded_capture_drains_megabyte_streams_and_reports_incomplete_line() {
    let dir = tempfile::tempdir().unwrap();
    let witness = dir.path().join("finished");
    let mut j = job(
        "import sys; sys.stdout.write('x'*(1024*1024)); sys.stdout.flush(); open(sys.argv[1],'w').write('finished')",
    );
    j.spec["argv"].as_array_mut().unwrap().push(json!(witness));
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        InvokeError::of(&error),
        Some(InvokeError::BadOutput { item: 1, .. })
    ));
    assert_eq!(std::fs::read_to_string(&witness).unwrap(), "finished");
    let j = job(
        "import sys; sys.stdout.write('{}\\n'+'x'*(1024*1024)); sys.stderr.write('e'*(1024*1024))",
    );
    let error = ProcessInvoker
        .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        InvokeError::of(&error),
        Some(InvokeError::BadOutput { item: 2, .. })
    ));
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
    assert_eq!(
        InvokeError::of(&error).map(|e| e.code()),
        Some(codes::EXITED)
    );
    assert!(matches!(
        InvokeError::of(&error),
        Some(InvokeError::Exited { code: 3, .. })
    ));
    assert_eq!(error.message().len(), 4096);
    assert_eq!(sc_invoke::MAX_OUTPUT_BYTES, 65536);
}

#[tokio::test]
async fn isolated_daemon_environment() {
    let _guard = hexide_testing::HangGuard::new();
    if std::env::var_os("SC_INVOKE_ENV_FIXTURE").is_none() {
        let mut environment = hexide_testing::declared_env(&["PATH", "SYSTEMROOT"]);
        environment.insert("SC_INVOKE_ENV_FIXTURE".into(), "1".into());
        environment.insert("SECRET".into(), "x".into());
        let executable = std::env::current_exe().unwrap();
        let mut command = hexide_testing::child(executable.to_str().unwrap(), &environment);
        command.args(["--exact", "isolated_daemon_environment", "--nocapture"]);
        let output = hexide_testing::output_guarded(command, &"isolated environment child");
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
    let _guard = hexide_testing::HangGuard::new();
    let Some(fixtures) = std::env::var_os("SC_INVOKE_PATH_FIXTURE") else {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let hook = dir.path().join("sc-invoke-fixture-hook");
        std::fs::write(&hook, "#!/bin/sh\necho '{\"fixture\":1}'\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut environment = hexide_testing::declared_env(&["SYSTEMROOT"]);
        environment.insert(
            "SC_INVOKE_PATH_FIXTURE".into(),
            dir.path().to_str().unwrap().into(),
        );
        environment.insert("PATH".into(), dir.path().to_str().unwrap().into());
        let executable = std::env::current_exe().unwrap();
        let mut command = hexide_testing::child(executable.to_str().unwrap(), &environment);
        command.args([
            "--exact",
            "bare_program_name_uses_daemon_path_with_empty_env",
            "--nocapture",
        ]);
        let output = hexide_testing::output_guarded(command, &"daemon path child");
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
        timeout: hexide_testing::HANG_GUARD,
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
            .code(),
        codes::SPAWN_FAILED
    );
}

#[tokio::test]
async fn oversized_spec_errors_are_bounded_before_launch() {
    for invoker in [&ProcessInvoker as &dyn Invoker, &PythonInvoker] {
        let job = Job {
            kind: invoker.kind(),
            spec: json!({("x".repeat(5000)): true}),
            timeout: hexide_testing::HANG_GUARD,
        };
        let error = invoker.validate(&job.spec).unwrap_err();
        assert_eq!(error.code(), codes::INVALID_SPEC);
        assert_eq!(error.message().len(), 4096);
        let invoked = invoker
            .invoke(&job, &Value::Null, &Env::new(), CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(invoked.message(), error.message());
        assert_eq!(invoked.code(), error.code());
    }
}

// The source is implemented by a consumer, outside sc-invoke.
struct ConsumerSource;
impl sc_invoke::EnvSource for ConsumerSource {
    fn name(&self) -> &str {
        "consumer"
    }
    fn source(&self, cwd: &std::path::Path) -> Result<Env, sc_error::Error> {
        Ok(Env::from([
            ("FROM_SOURCE".into(), "base".into()),
            ("SOURCE_CWD".into(), cwd.to_string_lossy().into_owned()),
            ("OVERRIDE".into(), "source".into()),
        ]))
    }
}

#[tokio::test]
async fn selected_environment_reaches_real_child_without_ambient_inheritance() {
    let _guard = hexide_testing::HangGuard::new();
    if std::env::var_os("SC_INVOKE_ENV_SELECTED_FIXTURE").is_none() {
        let mut environment = hexide_testing::declared_env(&["PATH", "SYSTEMROOT"]);
        environment.insert("SC_INVOKE_ENV_SELECTED_FIXTURE".into(), "1".into());
        environment.insert("SELECTED".into(), "daemon".into());
        environment.insert("SECRET".into(), "hidden".into());
        let executable = std::env::current_exe().unwrap();
        let mut command = hexide_testing::child(executable.to_str().unwrap(), &environment);
        command.args([
            "--exact",
            "selected_environment_reaches_real_child_without_ambient_inheritance",
            "--nocapture",
        ]);
        let output = hexide_testing::output_guarded(command, &"selected environment child");
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let mut registry = Invokers::new();
    registry.register(Box::new(ProcessInvoker)).unwrap();
    registry
        .env_sources_mut()
        .register(Box::new(ConsumerSource))
        .unwrap();
    let source_name = sc_invoke::EnvSourceName::new("consumer").unwrap();
    assert_eq!(
        registry.env_sources().get(&source_name).unwrap().name(),
        "consumer"
    );
    let mut j = job("import os,json; print(json.dumps(dict(os.environ)))");
    let cwd = tempfile::tempdir().unwrap();
    j.spec["cwd"] = json!(cwd.path());
    j.spec["env_source"] = json!("consumer");
    j.spec["env_passthrough"] = json!(["SELECTED", "MISSING_SC_INVOKE_FIXTURE"]);
    j.spec["env"] = json!({"OVERRIDE": "job"});
    let caller = Env::from([("OVERRIDE".into(), "caller".into())]);
    let output = registry
        .invoke(&j, &Value::Null, &caller, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(output[0]["FROM_SOURCE"], "base");
    assert_eq!(output[0]["SOURCE_CWD"], json!(cwd.path()));
    assert_eq!(output[0]["SELECTED"], "daemon");
    assert_eq!(output[0]["OVERRIDE"], "caller");
    assert!(output[0].get("SECRET").is_none());
    assert!(output[0].get("MISSING_SC_INVOKE_FIXTURE").is_none());
}

#[tokio::test(start_paused = true)]
async fn source_resolution_precedes_invoker_timeout_start() {
    use std::sync::{Arc, Mutex, mpsc};
    let _guard = hexide_testing::HangGuard::new();
    struct BlockingSource {
        started: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        release: Mutex<mpsc::Receiver<()>>,
    }
    impl sc_invoke::EnvSource for BlockingSource {
        fn name(&self) -> &str {
            "blocking"
        }
        fn source(&self, _: &std::path::Path) -> Result<Env, sc_error::Error> {
            self.started
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            self.release.lock().unwrap().recv().unwrap();
            Ok(Env::new())
        }
    }
    struct TimedInvoker {
        invoked_at: Arc<Mutex<Option<tokio::time::Instant>>>,
        started: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    }
    #[async_trait::async_trait]
    impl Invoker for TimedInvoker {
        fn kind(&self) -> JobKind {
            JobKind::new("timed").unwrap()
        }
        fn validate(&self, _: &Value) -> Result<(), sc_error::Error> {
            Ok(())
        }
        async fn invoke(
            &self,
            job: &Job,
            _: &Value,
            _: &Env,
            _: CancellationToken,
        ) -> Result<Vec<Value>, sc_error::Error> {
            *self.invoked_at.lock().unwrap() = Some(tokio::time::Instant::now());
            let deadline = tokio::time::timeout(job.timeout, std::future::pending::<()>());
            self.started
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            deadline
                .await
                .map_err(|_| codes::timed_out("controlled timeout"))?;
            Ok(vec![])
        }
    }
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, receiver) = mpsc::channel();
    let invoked_at = Arc::new(Mutex::new(None));
    let (invoker_started, invoker_ready) = tokio::sync::oneshot::channel();
    let mut registry = Invokers::new();
    registry
        .register(Box::new(TimedInvoker {
            invoked_at: invoked_at.clone(),
            started: Mutex::new(Some(invoker_started)),
        }))
        .unwrap();
    registry
        .env_sources_mut()
        .register(Box::new(BlockingSource {
            started: Mutex::new(Some(started)),
            release: Mutex::new(receiver),
        }))
        .unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let job = Job {
        kind: JobKind::new("timed").unwrap(),
        spec: json!({"env_source":"blocking", "cwd": cwd.path()}),
        timeout: Duration::from_secs(1),
    };
    let start = tokio::time::Instant::now();
    let task = tokio::spawn(async move {
        registry
            .invoke(&job, &Value::Null, &Env::new(), CancellationToken::new())
            .await
    });
    ready.await.unwrap();
    assert!(invoked_at.lock().unwrap().is_none());
    tokio::time::advance(Duration::from_secs(20)).await;
    release.send(()).unwrap();
    invoker_ready.await.unwrap();
    assert_eq!(
        *invoked_at.lock().unwrap(),
        Some(start + Duration::from_secs(20))
    );
    tokio::time::advance(Duration::from_millis(999)).await;
    assert!(!task.is_finished());
    tokio::time::advance(Duration::from_millis(1)).await;
    assert_eq!(task.await.unwrap().unwrap_err().code(), codes::TIMED_OUT);
}

#[tokio::test]
async fn source_panic_is_a_typed_run_error_and_next_run_succeeds() {
    struct PanicSource;
    impl sc_invoke::EnvSource for PanicSource {
        fn name(&self) -> &str {
            "panic"
        }
        fn source(&self, _: &std::path::Path) -> Result<Env, sc_error::Error> {
            panic!("private source panic")
        }
    }
    let mut registry = Invokers::new();
    registry.register(Box::new(Echo("echo"))).unwrap();
    registry
        .env_sources_mut()
        .register(Box::new(PanicSource))
        .unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let mut job = Job {
        kind: JobKind::new("echo").unwrap(),
        spec: json!({"env_source":"panic", "cwd": cwd.path()}),
        timeout: Duration::from_secs(1),
    };
    let error = registry
        .invoke(&job, &json!({}), &Env::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), codes::ENV_SOURCE_FAILED);
    assert!(!error.to_json().contains("private source panic"));
    job.spec["env_source"] = json!("map");
    assert_eq!(
        registry
            .invoke(
                &job,
                &json!({"ok":true}),
                &Env::new(),
                CancellationToken::new()
            )
            .await
            .unwrap(),
        vec![json!({"ok":true})]
    );
}

#[tokio::test]
async fn framework_environment_keys_work_for_both_builtin_kinds() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.py");
    std::fs::write(
        &script,
        "import os,json; print(json.dumps({'value': os.environ['VALUE']}))",
    )
    .unwrap();
    let executable = python();
    let mut invokers = Invokers::new();
    invokers.register(Box::new(ProcessInvoker)).unwrap();
    invokers.register(Box::new(PythonInvoker)).unwrap();
    let cases = [
        (
            "process",
            json!({"argv": [executable, "-c", "import os,json; print(json.dumps({'value': os.environ['VALUE']}))"]}),
        ),
        (
            "python",
            json!({"script": script, "interpreter": executable}),
        ),
    ];
    for (kind, mut spec) in cases {
        spec["env_source"] = json!("map");
        spec["env"] = json!({"VALUE": "from-job"});
        spec["env_passthrough"] = json!([]);
        let invoker = invokers.get(&JobKind::new(kind).unwrap()).unwrap();
        invoker.validate(&spec).unwrap();
        let mut unknown = spec.clone();
        unknown["unexpected"] = json!(true);
        assert_eq!(
            invoker.validate(&unknown).unwrap_err().code(),
            codes::INVALID_SPEC
        );
        let job = Job {
            kind: JobKind::new(kind).unwrap(),
            spec,
            timeout: hexide_testing::HANG_GUARD,
        };
        assert_eq!(
            invokers
                .invoke(&job, &Value::Null, &Env::new(), CancellationToken::new())
                .await
                .unwrap(),
            vec![json!({"value": "from-job"})]
        );
    }
}
