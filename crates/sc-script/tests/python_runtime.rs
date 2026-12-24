//! The Python bridge behind a [`ScriptRuntime`]: registration, typed results,
//! hot reload through the runtime and runtime shutdown reaping every worker.

use sc_command::{AccessMode, OpName};
use sc_script::python::PythonEngine;
use sc_script::testing::case_host;
use sc_script::{
    CallInfo, RuntimeBuilder, Script, ScriptEndpoint, ScriptError, ScriptHandle, ScriptRuntime,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const MAX: Duration = Duration::from_secs(30);

fn python3_available() -> bool {
    let ok = std::process::Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("SKIPPED: python3 is not installed; the Python bridge tests need it");
    }
    ok
}

fn script_file(name: &str, text: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("sc-script-python-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.py"));
    std::fs::write(&path, text).unwrap();
    path
}

fn runtime(engine: &PythonEngine, reload: bool) -> ScriptRuntime {
    RuntimeBuilder::new(Arc::new(case_host()))
        .reload(reload)
        .python_engine(Arc::new(engine.clone()))
        .build()
        .unwrap()
}

fn engine() -> PythonEngine {
    PythonEngine::builder()
        .project_dir(env!("CARGO_MANIFEST_DIR"))
        .interpreter("python3", Vec::<&str>::new())
        .build()
        .unwrap()
}

fn endpoint(name: &'static str, file: PathBuf) -> ScriptEndpoint<Value, Value> {
    ScriptEndpoint::new(
        OpName::new(name).expect("valid op name"),
        Script::python(file),
    )
}

async fn call(handle: &ScriptHandle<Value, Value>, input: Value) -> Result<Value, ScriptError> {
    handle.call(&input, CallInfo::default()).await
}

#[tokio::test]
async fn a_python_endpoint_reads_and_writes_through_the_runtime() {
    if !python3_available() {
        return;
    }
    let engine = engine();
    let rt = runtime(&engine, false);
    let create = rt
        .register(
            endpoint(
                "widget.create",
                script_file(
                    "create",
                    "made = transaction({'store': 'main', 'steps': [{'op': 'insert', \
                     'table': 'widgets', 'row': {'name': input['name'], 'qty': 1}}]})\n\
                     row = store_get({'store': 'main', 'table': 'widgets', 'key': made[0]['key']})\n\
                     result = [{'id': row['id'], 'name': row['name']}]",
                ),
            )
            .access(AccessMode::ReadWrite),
            MAX,
        )
        .unwrap();
    assert_eq!(
        call(&create, json!({"name": "gear"})).await.unwrap(),
        json!({"id": 1, "name": "gear"})
    );
    let list = rt
        .register(
            endpoint(
                "widget.list",
                script_file(
                    "list",
                    "result = [{'n': store_count({'store': 'main', 'table': 'widgets'})}]",
                ),
            ),
            MAX,
        )
        .unwrap();
    assert_eq!(call(&list, json!({})).await.unwrap(), json!({"n": 1}));
    rt.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
}

#[tokio::test]
async fn a_read_only_python_endpoint_cannot_write_and_a_bare_dict_is_an_error() {
    if !python3_available() {
        return;
    }
    let engine = engine();
    let rt = runtime(&engine, false);
    let write = rt
        .register(
            endpoint(
                "widget.sneak",
                script_file(
                    "sneak",
                    "transaction({'store': 'main', 'steps': [{'op': 'insert', \
                     'table': 'widgets', 'row': {'name': 'x', 'qty': 1}}]})\nresult = [{}]",
                ),
            ),
            MAX,
        )
        .unwrap();
    let err = call(&write, json!({})).await.unwrap_err();
    assert!(
        matches!(&err, ScriptError::Script { message } if message.contains("HostError")),
        "{err:?}"
    );
    let bare = rt
        .register(
            endpoint("widget.bare", script_file("bare", "result = {'a': 1}")),
            MAX,
        )
        .unwrap();
    let err = call(&bare, json!({})).await.unwrap_err();
    assert!(matches!(err, ScriptError::Script { .. }), "{err:?}");
    rt.shutdown().await;
}

#[tokio::test]
async fn editing_the_script_file_restarts_the_worker_when_reload_is_on() {
    if !python3_available() {
        return;
    }
    let engine = engine();
    let rt = runtime(&engine, true);
    let path = script_file(
        "reloaded",
        "import os\nresult = [{'v': 1, 'pid': os.getpid()}]",
    );
    let handle = rt
        .register(endpoint("widget.reload", path.clone()), MAX)
        .unwrap();
    let first = call(&handle, json!({})).await.unwrap();
    assert_eq!(first["v"], 1);
    assert_eq!(call(&handle, json!({})).await.unwrap()["pid"], first["pid"]);
    std::fs::write(&path, "import os\nresult = [{'v': 2, 'pid': os.getpid()}]").unwrap();
    let second = call(&handle, json!({})).await.unwrap();
    assert_eq!(second["v"], 2);
    assert_ne!(second["pid"], first["pid"]);
    assert_eq!(engine.live_workers(), 1);
    rt.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
}

#[tokio::test]
async fn runtime_shutdown_reaps_the_pool_and_refuses_new_calls() {
    if !python3_available() {
        return;
    }
    let engine = engine();
    let rt = runtime(&engine, false);
    let handle = rt
        .register(
            endpoint("widget.noop", script_file("noop", "result = [{}]")),
            MAX,
        )
        .unwrap();
    call(&handle, json!({})).await.unwrap();
    assert_eq!(engine.live_workers(), 1);
    rt.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
    let err = call(&handle, json!({})).await.unwrap_err();
    assert!(matches!(err, ScriptError::ShutDown), "{err:?}");
}

#[tokio::test]
async fn a_python_endpoint_without_an_engine_fails_at_registration() {
    let rt = RuntimeBuilder::new(Arc::new(case_host())).build().unwrap();
    let err = rt
        .register(
            endpoint("widget.none", script_file("none", "result = [{}]")),
            MAX,
        )
        .unwrap_err();
    assert!(
        matches!(err, ScriptError::NoEngine { kind: "python" }),
        "{err:?}"
    );
}
