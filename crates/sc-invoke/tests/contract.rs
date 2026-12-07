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
    let mut env = Env::from([
        ("A".into(), "1".into()),
        ("PYTHONCOERCECLOCALE".into(), "0".into()),
        ("PYTHONUTF8".into(), "1".into()),
    ]);
    // macOS Python may initialize this variable itself; supply it explicitly
    // so the assertion still compares every key to the caller's entire map.
    #[cfg(target_os = "macos")]
    {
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
    }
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
#[cfg(unix)]
async fn running_tree() -> (
    tokio::task::JoinHandle<Result<Vec<Value>, InvokeError>>,
    CancellationToken,
    tokio::net::TcpStream,
) {
    use tokio::io::AsyncReadExt;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let j = job(&format!(
        "import os,socket,struct\ns=socket.create_connection(('127.0.0.1',{}))\nr,w=os.pipe()\npid=os.fork()\nif pid == 0:\n os.close(r); os.write(w,b'R'); os.close(w); s.recv(1)\nelse:\n os.close(w); assert os.read(r,1)==b'R'; os.close(r); print(os.getpid(),pid,flush=True); s.sendall(struct.pack('!II',os.getpid(),pid)); s.recv(1)",
        address.port()
    ));
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let task = tokio::spawn(async move {
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), token)
            .await
    });
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(1800), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let mut ready = [0; 8];
    tokio::time::timeout(Duration::from_secs(1800), stream.read_exact(&mut ready))
        .await
        .unwrap()
        .unwrap();
    let parent = u32::from_be_bytes(ready[..4].try_into().unwrap());
    let grandchild = u32::from_be_bytes(ready[4..].try_into().unwrap());
    assert!(parent > 0 && grandchild > 0 && parent != grandchild);
    (task, cancel, stream)
}
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_and_future_drop_kill_a_ready_parent_and_grandchild() {
    use tokio::io::AsyncReadExt;
    let (task, cancel, mut stream) = running_tree().await;
    cancel.cancel();
    assert_eq!(task.await.unwrap().unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1800), stream.read_u8())
            .await
            .unwrap()
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::UnexpectedEof
    );
    let (task, _, mut stream) = running_tree().await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1800), stream.read_u8())
            .await
            .unwrap()
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::UnexpectedEof
    );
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

#[test]
fn isolated_daemon_environment() {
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
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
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
    });
}
