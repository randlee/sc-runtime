#![cfg(feature = "async")]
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
            Err(InvokeError::new(ErrorKind::InvalidSpec, "object required"))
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
        ErrorKind::BadOutput { line: 2 }
    );
    let j = job("print('[]')");
    assert_eq!(
        ProcessInvoker
            .invoke(&j, &json!(null), &Env::new(), CancellationToken::new())
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BadOutput { line: 1 }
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
        InvokeError::new(ErrorKind::Exited { code: Some(3) }, "bad")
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
        "import socket,os; s=socket.create_connection(('127.0.0.1',{})); pid=os.fork(); s.sendall(b'C' if pid==0 else b'P'); s.recv(1)",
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
    let mut ready = [0; 2];
    tokio::time::timeout(Duration::from_secs(1800), stream.read_exact(&mut ready))
        .await
        .unwrap()
        .unwrap();
    ready.sort();
    assert_eq!(&ready, b"CP");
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
