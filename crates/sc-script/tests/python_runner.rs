#![cfg(feature = "python")]

use hexide_testing::{HANG_GUARD, await_guarded};
use pyo3::{
    prelude::*,
    types::{PyDict, PyModule},
};
use sc_command::{AccessMode, OpName};
use sc_script::{Script, ScriptEndpoint, ScriptError, python::PythonRunner};
use serde_json::{Value, json};
use std::{
    ffi::CString,
    num::NonZeroUsize,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI32, Ordering},
        mpsc,
    },
};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

fn endpoint(file: &str) -> ScriptEndpoint {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/python")
        .join(file);
    ScriptEndpoint::new(OpName::new("example.python").unwrap(), Script::Python(path))
        .timeout(HANG_GUARD)
}
fn runner(threads: usize, connect: Option<Py<PyAny>>) -> PythonRunner {
    PythonRunner::new(NonZeroUsize::new(threads).unwrap(), connect).unwrap()
}
fn objects() -> Py<PyDict> {
    Python::attach(|py| PyDict::new(py).unbind())
}

#[tokio::test]
async fn invalid_input_and_configuration_use_argument_code() {
    let invalid_threads = PythonRunner::new(
        NonZeroUsize::new(tokio::sync::Semaphore::MAX_PERMITS + 1).unwrap(),
        None,
    );
    let error = match invalid_threads {
        Err(error) => error,
        Ok(_) => panic!("invalid pool size accepted"),
    };
    assert_eq!(ScriptError::of(&error), Some(ScriptError::InvalidInput {}));
    assert_eq!(error.class(), sc_error::standard::ARGUMENT);

    let runner = runner(1, None);
    let wrong = ScriptEndpoint::new(
        OpName::new("example.wrong").unwrap(),
        Script::Monty(PathBuf::new()),
    );
    for (ep, input) in [(wrong, json!({})), (endpoint("basic.py"), json!([]))] {
        let error = guarded(runner.call(&ep, input, objects(), CancellationToken::new()))
            .await
            .unwrap_err();
        assert_eq!(ScriptError::of(&error), Some(ScriptError::InvalidInput {}));
        assert_eq!(error.class(), sc_error::standard::ARGUMENT);
    }
}
fn callable(code: &str) -> (Py<PyAny>, Py<PyModule>) {
    Python::attach(|py| {
        let code = CString::new(code).unwrap();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let name = CString::new(format!(
            "test_connect_{}",
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
        .unwrap();
        let module = PyModule::from_code(py, &code, c"test_connect.py", &name).unwrap();
        (module.getattr("connect").unwrap().unbind(), module.unbind())
    })
}
async fn guarded<F: std::future::Future>(f: F) -> F::Output {
    await_guarded(f, &"Python runner test").await
}

#[pyclass]
struct State {
    value: Arc<AtomicI32>,
}
#[pymethods]
impl State {
    #[getter]
    fn value(&self) -> i32 {
        self.value.load(Ordering::SeqCst)
    }
}

#[pyclass]
struct Gate {
    entered: Mutex<Option<oneshot::Sender<()>>>,
    release: Mutex<mpsc::Receiver<()>>,
}
#[pyclass]
struct CloseSignal {
    sent: Mutex<Option<oneshot::Sender<()>>>,
}
#[pymethods]
impl CloseSignal {
    fn notify(&self) {
        if let Some(sender) = self.sent.lock().unwrap().take() {
            let _ = sender.send(());
        }
    }
}
#[pymethods]
impl Gate {
    fn wait(&self, py: Python<'_>) -> PyResult<()> {
        if let Some(entered) = self.entered.lock().unwrap().take() {
            let _ = entered.send(());
        }
        py.detach(|| self.release.lock().unwrap().recv())
            .map_err(|error| pyo3::exceptions::PyRuntimeError::new_err(error.to_string()))
    }
}
fn gated_objects() -> (Py<PyDict>, oneshot::Receiver<()>, mpsc::Sender<()>) {
    let (entered_tx, entered_rx) = oneshot::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let objects = Python::attach(|py| {
        let dict = PyDict::new(py);
        dict.set_item(
            "gate",
            Py::new(
                py,
                Gate {
                    entered: Mutex::new(Some(entered_tx)),
                    release: Mutex::new(release_rx),
                },
            )
            .unwrap(),
        )
        .unwrap();
        dict.unbind()
    });
    (objects, entered_rx, release_tx)
}

#[tokio::test]
async fn returns_json_and_reads_live_objects_without_a_connection() {
    let value = Arc::new(AtomicI32::new(3));
    let objects = Python::attach(|py| {
        let dict = PyDict::new(py);
        dict.set_item(
            "state",
            Py::new(
                py,
                State {
                    value: value.clone(),
                },
            )
            .unwrap(),
        )
        .unwrap();
        dict.unbind()
    });
    let runner = runner(1, None);
    let ep = endpoint("basic.py");
    let first = Python::attach(|py| objects.clone_ref(py));
    assert_eq!(
        guarded(runner.call(&ep, json!({"n": 1}), first, CancellationToken::new()))
            .await
            .unwrap(),
        json!({"n": 2, "value": 3, "no_conn": true})
    );
    value.store(9, Ordering::SeqCst);
    assert_eq!(
        guarded(runner.call(&ep, json!({"n": 1}), objects, CancellationToken::new()))
            .await
            .unwrap()["value"],
        9
    );
}

#[tokio::test]
async fn two_slots_reject_a_third_and_release_before_reply() {
    let runner = Arc::new(runner(2, None));
    let (a, a_started, a_release) = gated_objects();
    let (b, b_started, b_release) = gated_objects();
    let a_runner = runner.clone();
    let a_call = tokio::spawn(async move {
        a_runner
            .call(&endpoint("gate.py"), json!({}), a, CancellationToken::new())
            .await
    });
    let b_runner = runner.clone();
    let b_call = tokio::spawn(async move {
        b_runner
            .call(&endpoint("gate.py"), json!({}), b, CancellationToken::new())
            .await
    });
    guarded(a_started).await.unwrap();
    guarded(b_started).await.unwrap();
    assert!(matches!(
        guarded(runner.call(
            &endpoint("gate.py"),
            json!({}),
            objects(),
            CancellationToken::new()
        ))
        .await,
        Err(e) if ScriptError::of(&e) == Some(ScriptError::Busy {})
    ));
    a_release.send(()).unwrap();
    b_release.send(()).unwrap();
    guarded(a_call).await.unwrap().unwrap();
    guarded(b_call).await.unwrap().unwrap();
    let value = Arc::new(AtomicI32::new(5));
    let objects = Python::attach(|py| {
        let dict = PyDict::new(py);
        dict.set_item("state", Py::new(py, State { value }).unwrap())
            .unwrap();
        dict.unbind()
    });
    assert!(
        guarded(runner.call(
            &endpoint("basic.py"),
            json!({"n": 1}),
            objects,
            CancellationToken::new()
        ))
        .await
        .is_ok()
    );
}

#[tokio::test]
async fn five_threads_allow_five_simultaneous_calls() {
    let runner = Arc::new(runner(5, None));
    let mut calls = Vec::new();
    let mut releases = Vec::new();
    for _ in 0..5 {
        let (gate_objects, entered, release) = gated_objects();
        let worker = runner.clone();
        calls.push(tokio::spawn(async move {
            worker
                .call(
                    &endpoint("gate.py"),
                    json!({}),
                    gate_objects,
                    CancellationToken::new(),
                )
                .await
        }));
        guarded(entered).await.unwrap();
        releases.push(release);
    }
    assert!(matches!(
        guarded(runner.call(
            &endpoint("gate.py"),
            json!({}),
            objects(),
            CancellationToken::new()
        ))
        .await,
        Err(e) if ScriptError::of(&e) == Some(ScriptError::Busy {})
    ));
    for release in releases {
        release.send(()).unwrap();
    }
    for call in calls {
        guarded(call).await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn concurrent_scripts_use_distinct_module_globals() {
    let runner = Arc::new(runner(2, None));
    let (gate_objects, entered, release) = gated_objects();
    let worker = runner.clone();
    let first = tokio::spawn(async move {
        worker
            .call(
                &endpoint("gate.py"),
                json!({}),
                gate_objects,
                CancellationToken::new(),
            )
            .await
    });
    guarded(entered).await.unwrap();
    let objects = Python::attach(|py| {
        let dict = PyDict::new(py);
        dict.set_item(
            "state",
            Py::new(
                py,
                State {
                    value: Arc::new(AtomicI32::new(7)),
                },
            )
            .unwrap(),
        )
        .unwrap();
        dict.unbind()
    });
    let second = guarded(runner.call(
        &endpoint("basic.py"),
        json!({"n": 1}),
        objects,
        CancellationToken::new(),
    ))
    .await
    .unwrap();
    assert_eq!(second, json!({"n": 2, "value": 7, "no_conn": true}));
    release.send(()).unwrap();
    assert_eq!(
        guarded(first).await.unwrap().unwrap(),
        json!({"ok": true, "token": "gate"})
    );
}

#[tokio::test]
async fn completed_script_module_is_removed() {
    let result = guarded(runner(1, None).call(
        &endpoint("module_name.py"),
        json!({}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap();
    let name = result["module"].as_str().unwrap();
    Python::attach(|py| {
        let modules = PyModule::import(py, "sys")
            .unwrap()
            .getattr("modules")
            .unwrap();
        assert!(!modules.contains(name).unwrap());
    });
}

#[tokio::test]
async fn timeout_and_cancel_leave_a_busy_slot_until_python_finishes() {
    for cancel_case in [false, true] {
        let runner = Arc::new(runner(1, None));
        let (gate_objects, entered, release) = gated_objects();
        let (deadline_tx, deadline_rx) = oneshot::channel::<()>();
        let cancel = CancellationToken::new();
        let trigger = cancel.clone();
        let worker = runner.clone();
        let call = tokio::spawn(async move {
            worker
                .call_until(
                    &endpoint("gate.py"),
                    json!({}),
                    gate_objects,
                    cancel,
                    async {
                        let _ = deadline_rx.await;
                    },
                )
                .await
        });
        guarded(entered).await.unwrap();
        if cancel_case {
            trigger.cancel();
        } else {
            deadline_tx.send(()).unwrap();
        }
        let error = guarded(call).await.unwrap().unwrap_err();
        assert!(if cancel_case {
            ScriptError::of(&error) == Some(ScriptError::Cancelled {})
        } else {
            ScriptError::of(&error) == Some(ScriptError::Timeout {})
        });
        assert!(matches!(
            guarded(runner.call(
                &endpoint("gate.py"),
                json!({}),
                objects(),
                CancellationToken::new()
            ))
            .await,
            Err(e) if ScriptError::of(&e) == Some(ScriptError::Busy {})
        ));
        release.send(()).unwrap();
    }
}

#[tokio::test]
async fn connection_receives_access_timeout_sql_and_close() {
    let (connect, module) = callable(
        r#"
events = []
class Conn:
    def execute(self, sql):
        events.append(sql)
        return self
    def fetchall(self): return [[42]]
    def close(self): events.append('closed')
def connect(access, timeout):
    events.append([access, timeout])
    return Conn()
"#,
    );
    let ep = endpoint("sql.py")
        .access(AccessMode::ReadOnly)
        .timeout(std::time::Duration::from_secs(30));
    let result = guarded(runner(1, Some(connect)).call(
        &ep,
        json!({"sql": "SELECT 42"}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap();
    assert_eq!(result, json!({"rows": [[42]]}));
    Python::attach(|py| {
        let encoded: String = PyModule::import(py, "json")
            .unwrap()
            .call_method1("dumps", (module.bind(py).getattr("events").unwrap(),))
            .unwrap()
            .extract()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded).unwrap(),
            json!([["read-only", 30.0], "SELECT 42", "closed"])
        );
    });
}

#[tokio::test]
async fn closes_connection_after_a_timed_out_script_finishes() {
    let (connect, module) = callable(
        "class Conn:\n    def close(self): signal.notify()\ndef connect(access, timeout): return Conn()\n",
    );
    let (closed_tx, closed_rx) = oneshot::channel();
    Python::attach(|py| {
        module
            .bind(py)
            .setattr(
                "signal",
                Py::new(
                    py,
                    CloseSignal {
                        sent: Mutex::new(Some(closed_tx)),
                    },
                )
                .unwrap(),
            )
            .unwrap()
    });
    let runner = Arc::new(runner(1, Some(connect)));
    let (gate_objects, entered, release) = gated_objects();
    let (deadline_tx, deadline_rx) = oneshot::channel::<()>();
    let worker = runner.clone();
    let call = tokio::spawn(async move {
        worker
            .call_until(
                &endpoint("gate.py"),
                json!({}),
                gate_objects,
                CancellationToken::new(),
                async {
                    let _ = deadline_rx.await;
                },
            )
            .await
    });
    guarded(entered).await.unwrap();
    deadline_tx.send(()).unwrap();
    assert!(matches!(
        guarded(call).await.unwrap(),
        Err(e) if ScriptError::of(&e) == Some(ScriptError::Timeout {})
    ));
    release.send(()).unwrap();
    guarded(closed_rx).await.unwrap();
}

#[tokio::test]
async fn maps_handle_close_and_non_json_errors() {
    let plain = runner(1, None);
    for (mode, fragment) in [
        ("raise", "handle failure"),
        ("nonjson", "JSON serializable"),
    ] {
        let failure = guarded(plain.call(
            &endpoint("error.py"),
            json!({"mode": mode}),
            objects(),
            CancellationToken::new(),
        ))
        .await
        .unwrap_err();
        assert!(
            ScriptError::of(&failure) == Some(ScriptError::Script {})
                && failure.message().contains(fragment)
        );
    }
    let (connect, _) = callable(
        "class Conn:\n    def close(self): raise ValueError('close failure')\ndef connect(access, timeout): return Conn()\n",
    );
    let failure = guarded(runner(1, Some(connect)).call(
        &endpoint("error.py"),
        json!({"mode": "ok"}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap_err();
    assert!(
        ScriptError::of(&failure) == Some(ScriptError::Script {})
            && failure.message().contains("close failure")
    );
}

#[tokio::test]
async fn failing_connect_never_invokes_handle() {
    let (connect, _) =
        callable("def connect(access, timeout):\n    raise ValueError('connect failure')\n");
    let (called_tx, mut called_rx) = oneshot::channel();
    let objects = Python::attach(|py| {
        let dict = PyDict::new(py);
        dict.set_item(
            "signal",
            Py::new(
                py,
                CloseSignal {
                    sent: Mutex::new(Some(called_tx)),
                },
            )
            .unwrap(),
        )
        .unwrap();
        dict.unbind()
    });
    let failure = guarded(runner(1, Some(connect)).call(
        &endpoint("marker.py"),
        json!({}),
        objects,
        CancellationToken::new(),
    ))
    .await
    .unwrap_err();
    assert!(
        ScriptError::of(&failure) == Some(ScriptError::Script {})
            && failure.message().contains("connect failure")
    );
    assert!(matches!(
        called_rx.try_recv(),
        Err(oneshot::error::TryRecvError::Empty | oneshot::error::TryRecvError::Closed)
    ));
}

#[tokio::test]
async fn sqlite_connections_are_created_and_used_on_the_pool_thread() {
    let (connect, module) = callable(
        r#"
import sqlite3
events = []
def connect(access, timeout):
    events.append((access, timeout))
    return sqlite3.connect(':memory:', timeout=timeout)
"#,
    );
    let result = guarded(runner(1, Some(connect)).call(
        &endpoint("sql.py"),
        json!({"sql": "SELECT 42"}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap();
    assert_eq!(result, json!({"rows": [[42]]}));
    Python::attach(|py| {
        let events: Vec<(String, f64)> = module
            .bind(py)
            .getattr("events")
            .unwrap()
            .extract()
            .unwrap();
        assert_eq!(events, vec![("read-only".into(), HANG_GUARD.as_secs_f64())]);
    });
}

#[tokio::test]
async fn sqlite_read_write_transaction_persists() {
    let (connect, module) = callable(
        r#"
import sqlite3, tempfile, os
fd, path = tempfile.mkstemp(suffix='.sqlite')
os.close(fd)
db = sqlite3.connect(path)
db.execute('CREATE TABLE items (value TEXT NOT NULL)')
db.execute("INSERT INTO items VALUES ('before')")
db.commit()
db.close()
events = []
def connect(access, timeout):
    events.append(access)
    return sqlite3.connect(path, timeout=timeout)
def read():
    db = sqlite3.connect(path)
    value = db.execute('SELECT value FROM items').fetchone()[0]
    db.close()
    return value
def cleanup(): os.unlink(path)
"#,
    );
    let ep = endpoint("write.py").access(AccessMode::ReadWrite);
    guarded(runner(1, Some(connect)).call(&ep, json!({}), objects(), CancellationToken::new()))
        .await
        .unwrap();
    Python::attach(|py| {
        let module = module.bind(py);
        assert_eq!(
            module
                .call_method0("read")
                .unwrap()
                .extract::<String>()
                .unwrap(),
            "after"
        );
        assert_eq!(
            module
                .getattr("events")
                .unwrap()
                .extract::<Vec<String>>()
                .unwrap(),
            vec!["read-write"]
        );
        module.call_method0("cleanup").unwrap();
    });
}

#[tokio::test]
async fn overflowing_timeout_allows_a_successful_call() {
    let ep = endpoint("error.py").timeout(std::time::Duration::MAX);
    let value = guarded(runner(1, None).call(
        &ep,
        json!({"mode": "ok"}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap();
    assert_eq!(value, json!({"ok": true}));
}

#[tokio::test]
async fn zero_timeout_returns_timeout_before_starting_work() {
    let ep = endpoint("error.py").timeout(std::time::Duration::ZERO);
    assert!(matches!(
        runner(1, None)
            .call(
                &ep,
                json!({"mode": "ok"}),
                objects(),
                CancellationToken::new()
            )
            .await,
        Err(e) if ScriptError::of(&e) == Some(ScriptError::Timeout {})
    ));
}

#[tokio::test(start_paused = true)]
async fn call_timeout_keeps_worker_slot_until_script_finishes() {
    use std::future::Future;
    use std::task::{Context, Poll, Waker};
    let runner = runner(1, None);
    let (gate_objects, entered, release) = gated_objects();
    let ep = endpoint("gate.py").timeout(std::time::Duration::from_secs(10));
    let mut call = Box::pin(runner.call(&ep, json!({}), gate_objects, CancellationToken::new()));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(call.as_mut().poll(&mut context), Poll::Pending));
    let (started_tx, started_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = started_tx.send(entered.blocking_recv());
    });
    started_rx.recv_timeout(HANG_GUARD).unwrap().unwrap();
    tokio::time::advance(std::time::Duration::from_secs(10)).await;
    assert!(matches!(call.await, Err(e) if ScriptError::of(&e) == Some(ScriptError::Timeout {})));
    assert!(matches!(
        runner
            .call(&ep, json!({}), objects(), CancellationToken::new())
            .await,
        Err(e) if ScriptError::of(&e) == Some(ScriptError::Busy {})
    ));
    release.send(()).unwrap();
}

#[tokio::test]
async fn exception_text_survives_python_error_conversion() {
    let failure = guarded(runner(1, None).call(
        &endpoint("error.py"),
        json!({"mode":"bad_input"}),
        objects(),
        CancellationToken::new(),
    ))
    .await
    .unwrap_err();
    assert_eq!(ScriptError::of(&failure), Some(ScriptError::Script {}));
    assert_eq!(failure.message(), "bad input");
    Python::attach(|py| {
        let value = Py::new(py, sc_error_py::ScError::from(&failure)).unwrap();
        let value = value.bind(py);
        assert_eq!(
            value.getattr("code").unwrap().extract::<String>().unwrap(),
            "SCRIPT.FAILED"
        );
        assert_eq!(
            value
                .getattr("message")
                .unwrap()
                .extract::<String>()
                .unwrap(),
            "bad input"
        );
    });
}
