//! Engine-level tests of the Python bridge against the system `python3`.
//!
//! Nothing here sleeps or asserts timing. Blocking is driven by a host call
//! that never replies or a script that waits forever; kills are observed by
//! process exit (`live_workers`, and `kill -0` on the worker's pid).

use sc_command::AccessMode;
use sc_script::python::{EndpointMode, PythonEngine, PythonEngineBuilder};
use sc_script::testing::{MemoryHost, case_host, case_table};
use sc_script::{
    CallContext, ConfigAccess, ConfigEntry, EngineCall, GuardedHost, ReadOp, ReadReply,
    ScriptEngine, ScriptError, ScriptHost, ScriptSource, Step, StepOutcome,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::future::Future;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

const LONG: Duration = Duration::from_secs(3600);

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

macro_rules! require_python {
    () => {
        if !python3_available() {
            return;
        }
    };
}

fn size(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

fn builder() -> PythonEngineBuilder {
    PythonEngine::builder()
        .project_dir(env!("CARGO_MANIFEST_DIR"))
        .interpreter("python3", Vec::<&str>::new())
}

fn engine(size_of_shared: usize) -> PythonEngine {
    builder()
        .shared_pool_size(size(size_of_shared))
        .build()
        .unwrap()
}

fn source(path: &str, text: &str) -> Arc<ScriptSource> {
    Arc::new(ScriptSource {
        path: PathBuf::from(path),
        text: text.to_owned(),
        hash: Sha256::digest(text.as_bytes()).into(),
    })
}

/// A host that can pause or hang `config_get` calls and reports each one.
#[derive(Clone)]
struct TestHost {
    inner: MemoryHost,
    /// Receives the key of every `config_get` as it arrives.
    reached: Option<mpsc::UnboundedSender<String>>,
    /// `None` hangs `config_get` forever; `Some` holds it until a permit arrives.
    gate: Option<Arc<Semaphore>>,
}

impl TestHost {
    fn hanging() -> (Arc<Self>, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let host = Self {
            inner: MemoryHost::new(),
            reached: Some(tx),
            gate: None,
        };
        (Arc::new(host), rx)
    }

    fn gated() -> (Arc<Self>, mpsc::UnboundedReceiver<String>, Arc<Semaphore>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let gate = Arc::new(Semaphore::new(0));
        let host = Self {
            inner: MemoryHost::new(),
            reached: Some(tx),
            gate: Some(Arc::clone(&gate)),
        };
        (Arc::new(host), rx, gate)
    }
}

#[async_trait::async_trait]
impl ScriptHost for TestHost {
    async fn read(
        &self,
        ctx: &CallContext,
        store: &str,
        op: ReadOp,
    ) -> Result<ReadReply, ScriptError> {
        self.inner.read(ctx, store, op).await
    }
    async fn query(
        &self,
        ctx: &CallContext,
        store: &str,
        name: &str,
        params: &Value,
    ) -> Result<Value, ScriptError> {
        self.inner.query(ctx, store, name, params).await
    }
    async fn transaction(
        &self,
        ctx: &CallContext,
        store: &str,
        steps: Vec<Step>,
    ) -> Result<Vec<StepOutcome>, ScriptError> {
        self.inner.transaction(ctx, store, steps).await
    }
    async fn config_get(
        &self,
        ctx: &CallContext,
        key: &str,
    ) -> Result<Option<ConfigEntry>, ScriptError> {
        if let Some(reached) = &self.reached {
            reached.send(key.to_owned()).unwrap();
            match &self.gate {
                Some(gate) => gate.acquire().await.unwrap().forget(),
                None => std::future::pending::<()>().await,
            }
        }
        self.inner.config_get(ctx, key).await
    }
    async fn config_set(
        &self,
        ctx: &CallContext,
        key: &str,
        value: Value,
    ) -> Result<(), ScriptError> {
        self.inner.config_set(ctx, key, value).await
    }
    async fn log(
        &self,
        ctx: &CallContext,
        level: sc_observability_types::Level,
        message: &str,
        fields: Map<String, Value>,
    ) -> Result<(), ScriptError> {
        self.inner.log(ctx, level, message, fields).await
    }
}

fn guarded(host: Arc<dyn ScriptHost>, endpoint: &'static str, access: AccessMode) -> GuardedHost {
    GuardedHost::new(
        host,
        CallContext {
            endpoint,
            request_id: None,
            trace: None,
            access,
            config: ConfigAccess::ReadWrite,
            secrets: false,
        },
    )
}

fn engine_call(
    host: &GuardedHost,
    endpoint: &'static str,
    source: &Arc<ScriptSource>,
    input: Value,
    timeout: Duration,
    cancel: &CancellationToken,
) -> EngineCall {
    EngineCall {
        endpoint,
        source: Arc::clone(source),
        input,
        host: host.clone(),
        timeout,
        cancel: cancel.clone(),
    }
}

/// Runs `text` once as a read-only call on a fresh memory host.
async fn run_text(engine: &PythonEngine, text: &str) -> Result<Value, ScriptError> {
    run_on(engine, "t.run", AccessMode::ReadOnly, text, json!({})).await
}

async fn run_on(
    engine: &PythonEngine,
    endpoint: &'static str,
    access: AccessMode,
    text: &str,
    input: Value,
) -> Result<Value, ScriptError> {
    let host = guarded(Arc::new(case_host()), endpoint, access);
    // One path per text: a different text under one path is a hot reload.
    let digest = Sha256::digest(text.as_bytes());
    let path = format!(
        "t_{:02x}{:02x}{:02x}{:02x}.py",
        digest[0], digest[1], digest[2], digest[3]
    );
    let src = source(&path, text);
    let call = engine_call(
        &host,
        endpoint,
        &src,
        input,
        LONG,
        &CancellationToken::new(),
    );
    engine.run(call).await
}

const PID: &str = "import os\nresult = [{'pid': os.getpid()}]";

fn pid_of(value: &Value) -> u64 {
    value["pid"].as_u64().unwrap()
}

#[cfg(unix)]
fn process_exists(pid: u64) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[tokio::test]
async fn returns_the_script_result_and_stray_prints_do_not_corrupt_the_protocol() {
    require_python!();
    let engine = engine(1);
    let out = run_text(
        &engine,
        "print('noise on stdout')\nresult = [{'echo': input}]",
    )
    .await;
    assert_eq!(out.unwrap(), json!({"echo": {}}));
    // The same worker serves the next call: the protocol channel is intact.
    let out = run_on(
        &engine,
        "t.run",
        AccessMode::ReadOnly,
        "result = [{'x': input['x']}]",
        json!({"x": 5}),
    )
    .await;
    assert_eq!(out.unwrap(), json!({"x": 5}));
    assert_eq!(engine.spawned_workers(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn the_shared_case_table_gives_the_same_replies_through_the_bridge() {
    require_python!();
    let engine = engine(1);
    let cases = case_table();
    let input: Vec<Value> = cases
        .iter()
        .map(|c| json!({"method": c.method, "params": c.params}))
        .collect();
    let out = run_on(
        &engine,
        "t.cases",
        AccessMode::ReadWrite,
        "result = [{'replies': [host(c['method'], c['params']) for c in input]}]",
        Value::Array(input),
    )
    .await
    .unwrap();
    let replies = out["replies"].as_array().unwrap();
    assert_eq!(replies.len(), cases.len());
    for (case, reply) in cases.iter().zip(replies) {
        assert_eq!(reply, &case.expect, "case {}", case.name);
    }
    engine.shutdown().await;
}

#[tokio::test]
async fn host_errors_reach_the_script_as_typed_errors_it_can_handle() {
    require_python!();
    let engine = engine(1);
    let out = run_text(
        &engine,
        "try:\n    transaction({'store': 'main', 'steps': []})\nexcept HostError as e:\n    \
         result = [{'code': e.code, 'kind': e.data['kind'], 'op': e.data['operation']}]",
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        json!({"code": -32001, "kind": "access_denied", "op": "transaction"})
    );
    let out = run_text(
        &engine,
        "try:\n    host('nope', {})\nexcept HostError as e:\n    \
         result = [{'code': e.code, 'kind': e.data['kind']}]",
    )
    .await
    .unwrap();
    assert_eq!(out, json!({"code": -32602, "kind": "invalid_argument"}));
    engine.shutdown().await;
}

#[tokio::test]
async fn log_notifications_reach_the_host_log() {
    require_python!();
    let engine = engine(1);
    let memory = case_host();
    let host = guarded(Arc::new(memory.clone()), "t.log", AccessMode::ReadOnly);
    let src = source("log.py", "log('from python', 'warn', n=3)\nresult = [{}]");
    let call = engine_call(
        &host,
        "t.log",
        &src,
        json!({}),
        LONG,
        &CancellationToken::new(),
    );
    engine.run(call).await.unwrap();
    let events = format!("{:?}", memory.events());
    assert!(events.contains("from python"), "{events}");
    engine.shutdown().await;
}

#[tokio::test]
async fn a_script_exception_fails_the_call_and_keeps_the_worker() {
    require_python!();
    let engine = engine(1);
    let err = run_text(&engine, "raise ValueError('boom')")
        .await
        .unwrap_err();
    match err {
        ScriptError::Script { message } => {
            assert!(message.contains("ValueError: boom"), "{message}");
            assert!(message.contains("Traceback"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    let err = run_text(&engine, "result = [{'f': float('nan')}]")
        .await
        .unwrap_err();
    assert!(matches!(err, ScriptError::Script { .. }), "{err:?}");
    let ok = run_text(&engine, "result = [{}]").await.unwrap();
    assert_eq!(ok, json!({}));
    assert_eq!(
        engine.spawned_workers(),
        1,
        "the worker survived both errors"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_worker_that_dies_fails_the_call_and_is_replaced() {
    require_python!();
    let engine = engine(1);
    let err = run_text(&engine, "import os\nos._exit(3)")
        .await
        .unwrap_err();
    assert!(
        matches!(&err, ScriptError::Script { message } if message.contains("exited")),
        "{err:?}"
    );
    assert_eq!(engine.live_workers(), 0);
    run_text(&engine, "result = [{}]").await.unwrap();
    assert_eq!(engine.spawned_workers(), 2);
    engine.shutdown().await;
}

#[tokio::test]
async fn process_per_call_starts_and_reaps_one_process_per_call() {
    require_python!();
    let engine = builder()
        .default_mode(EndpointMode::PerCall)
        .build()
        .unwrap();
    let a = run_text(&engine, PID).await.unwrap();
    assert_eq!(engine.live_workers(), 0, "reaped when the call ended");
    let b = run_text(&engine, PID).await.unwrap();
    assert_ne!(pid_of(&a), pid_of(&b));
    assert_eq!(engine.spawned_workers(), 2);
    assert_eq!(engine.live_workers(), 0);
    #[cfg(unix)]
    assert!(!process_exists(pid_of(&a)) && !process_exists(pid_of(&b)));
    engine.shutdown().await;
}

#[tokio::test]
async fn a_pool_reuses_workers_up_to_its_size() {
    require_python!();
    let engine = engine(2);
    let a = run_text(&engine, PID).await.unwrap();
    let b = run_text(&engine, PID).await.unwrap();
    assert_eq!(
        pid_of(&a),
        pid_of(&b),
        "sequential calls reuse the idle worker"
    );
    assert_eq!(engine.spawned_workers(), 1);
    assert_eq!(engine.live_workers(), 1);
    engine.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
}

/// Polls a future exactly once, whatever it returns.
async fn poll_once<F: Future + Unpin>(future: &mut F) -> bool {
    std::future::poll_fn(|cx| Poll::Ready(std::pin::Pin::new(&mut *future).poll(cx).is_ready()))
        .await
}

async fn pool_blocks_second_call(pool_size: usize) -> (u64, PythonEngine) {
    let engine = engine(pool_size);
    let (host, mut reached, gate) = TestHost::gated();
    let host = guarded(host, "t.gate", AccessMode::ReadOnly);
    let src = source("gate.py", "config_get({'key': 'a'})\nresult = [{}]");
    let first = {
        let engine = engine.clone();
        let call = engine_call(
            &host,
            "t.gate",
            &src,
            json!({}),
            LONG,
            &CancellationToken::new(),
        );
        tokio::spawn(async move { engine.run(call).await })
    };
    assert_eq!(reached.recv().await.as_deref(), Some("a"));
    let second_call = engine_call(
        &host,
        "t.gate",
        &src,
        json!({}),
        LONG,
        &CancellationToken::new(),
    );
    let mut second = Box::pin(engine.run(second_call));
    // One poll: with a free slot it starts a worker at once, otherwise it waits.
    assert!(!poll_once(&mut second).await);
    let started_while_first_runs = engine.spawned_workers();
    gate.add_permits(2);
    first.await.unwrap().unwrap();
    // The second call may now run (if it was waiting) and finishes.
    while !poll_once(&mut second).await {
        tokio::task::yield_now().await;
    }
    drop(second);
    (started_while_first_runs, engine)
}

#[tokio::test]
async fn two_calls_on_a_pool_of_one_worker_run_one_after_the_other() {
    require_python!();
    let (started, engine) = pool_blocks_second_call(1).await;
    assert_eq!(started, 1, "the second call waited for the only worker");
    assert_eq!(engine.spawned_workers(), 1, "and then reused it");
    engine.shutdown().await;
}

#[tokio::test]
async fn two_calls_on_a_pool_of_two_workers_run_side_by_side() {
    require_python!();
    let (started, engine) = pool_blocks_second_call(2).await;
    assert_eq!(started, 2, "the second call got its own worker at once");
    engine.shutdown().await;
}

#[tokio::test]
async fn a_cancelled_call_kills_its_worker_before_returning() {
    require_python!();
    let engine = engine(2);
    let (host, mut reached) = TestHost::hanging();
    let host = guarded(host, "t.cancel", AccessMode::ReadOnly);
    // The worker reports its pid as the key of a host call that never replies.
    let src = source(
        "cancel.py",
        "import os\nconfig_get({'key': str(os.getpid())})\nresult = [{}]",
    );
    let cancel = CancellationToken::new();
    let call = engine_call(&host, "t.cancel", &src, json!({}), LONG, &cancel);
    let task = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.run(call).await })
    };
    let pid: u64 = reached.recv().await.unwrap().parse().unwrap();
    #[cfg(unix)]
    assert!(process_exists(pid));
    cancel.cancel();
    let err = task.await.unwrap().unwrap_err();
    assert!(matches!(err, ScriptError::Cancelled), "{err:?}");
    assert_eq!(
        engine.live_workers(),
        0,
        "killed and reaped, not returned to the pool"
    );
    #[cfg(unix)]
    assert!(!process_exists(pid));
    // The pool replaces it.
    run_text(&engine, "result = [{}]").await.unwrap();
    assert_eq!(engine.spawned_workers(), 2);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_call_that_outlives_its_timeout_is_stopped_and_its_worker_reaped() {
    require_python!();
    let engine = engine(1);
    let host = guarded(Arc::new(case_host()), "t.timeout", AccessMode::ReadOnly);
    // Blocks forever without a host call, so the outcome never depends on timing.
    let src = source(
        "timeout.py",
        "import threading\nthreading.Event().wait()\nresult = [{}]",
    );
    let call = engine_call(
        &host,
        "t.timeout",
        &src,
        json!({}),
        Duration::from_millis(1),
        &CancellationToken::new(),
    );
    let err = engine.run(call).await.unwrap_err();
    assert!(matches!(err, ScriptError::Timeout), "{err:?}");
    assert_eq!(engine.live_workers(), 0);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_dropped_call_future_kills_the_worker_and_shutdown_reaps_it() {
    require_python!();
    let engine = engine(1);
    let (host, mut reached) = TestHost::hanging();
    let host = guarded(host, "t.drop", AccessMode::ReadOnly);
    let src = source(
        "drop.py",
        "import os\nconfig_get({'key': str(os.getpid())})\nresult = [{}]",
    );
    let call = engine_call(
        &host,
        "t.drop",
        &src,
        json!({}),
        LONG,
        &CancellationToken::new(),
    );
    let mut run = Box::pin(engine.run(call));
    let pid: u64 = tokio::select! {
        key = reached.recv() => key.unwrap().parse().unwrap(),
        _ = &mut run => panic!("the call cannot finish"),
    };
    assert_eq!(engine.live_workers(), 1);
    drop(run);
    engine.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
    #[cfg(unix)]
    assert!(!process_exists(pid));
    let _ = pid;
}

#[tokio::test]
async fn a_changed_source_hash_restarts_the_pooled_worker() {
    require_python!();
    let engine = engine(1);
    let host = guarded(Arc::new(case_host()), "t.reload", AccessMode::ReadOnly);
    let token = CancellationToken::new();
    let v1 = source("reload.py", PID);
    let v2 = source("reload.py", &format!("{PID}\n# edited"));
    let run = |src: &Arc<ScriptSource>| {
        engine.run(engine_call(&host, "t.reload", src, json!({}), LONG, &token))
    };
    let a = pid_of(&run(&v1).await.unwrap());
    let b = pid_of(&run(&v1).await.unwrap());
    assert_eq!(a, b, "same hash: same worker");
    let c = pid_of(&run(&v2).await.unwrap());
    assert_ne!(a, c, "new hash: new worker");
    assert_eq!(engine.live_workers(), 1, "the old worker was reaped");
    #[cfg(unix)]
    assert!(!process_exists(a));
    engine.shutdown().await;
}

#[tokio::test]
async fn pools_are_separated_by_access_mode_and_by_pool_name() {
    require_python!();
    let engine = builder()
        .pool("batch", size(2))
        .endpoint("t.batch1", EndpointMode::Named("batch".into()))
        .endpoint("t.batch2", EndpointMode::Named("batch".into()))
        .endpoint("t.own1", EndpointMode::Dedicated(size(1)))
        .endpoint("t.own2", EndpointMode::Dedicated(size(1)))
        .build()
        .unwrap();
    let ro = AccessMode::ReadOnly;
    let rw = AccessMode::ReadWrite;
    let pid = |name: &'static str, mode| {
        let engine = engine.clone();
        async move { pid_of(&run_on(&engine, name, mode, PID, json!({})).await.unwrap()) }
    };
    let shared_ro = pid("t.shared1", ro).await;
    assert_eq!(
        shared_ro,
        pid("t.shared2", ro).await,
        "default pool is shared"
    );
    assert_ne!(
        shared_ro,
        pid("t.shared1", rw).await,
        "access modes never share"
    );
    let batch_ro = pid("t.batch1", ro).await;
    assert_eq!(
        batch_ro,
        pid("t.batch2", ro).await,
        "a named pool is shared"
    );
    assert_ne!(
        batch_ro,
        pid("t.batch2", rw).await,
        "also across access modes"
    );
    assert_ne!(batch_ro, shared_ro, "named pools are not the default pool");
    assert_ne!(
        pid("t.own1", ro).await,
        pid("t.own2", ro).await,
        "dedicated pools are per endpoint"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn shutdown_reaps_idle_workers_and_refuses_new_calls() {
    require_python!();
    let engine = engine(2);
    let a = pid_of(&run_text(&engine, PID).await.unwrap());
    let other = pid_of(
        &run_on(&engine, "t.x", AccessMode::ReadWrite, PID, json!({}))
            .await
            .unwrap(),
    );
    assert_eq!(engine.live_workers(), 2);
    engine.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
    #[cfg(unix)]
    assert!(!process_exists(a) && !process_exists(other));
    let _ = (a, other);
    let err = run_text(&engine, "result = [{}]").await.unwrap_err();
    assert!(matches!(err, ScriptError::ShutDown), "{err:?}");
    assert_eq!(
        engine.spawned_workers(),
        2,
        "no worker started after shutdown"
    );
}

#[tokio::test]
async fn shutdown_stops_a_call_in_flight_and_waits_for_its_worker() {
    require_python!();
    let engine = builder()
        .default_mode(EndpointMode::PerCall)
        .build()
        .unwrap();
    let (host, mut reached) = TestHost::hanging();
    let host = guarded(host, "t.flight", AccessMode::ReadOnly);
    let src = source(
        "flight.py",
        "import os\nconfig_get({'key': str(os.getpid())})\nresult = [{}]",
    );
    let call = engine_call(
        &host,
        "t.flight",
        &src,
        json!({}),
        LONG,
        &CancellationToken::new(),
    );
    let task = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.run(call).await })
    };
    let pid: u64 = reached.recv().await.unwrap().parse().unwrap();
    engine.shutdown().await;
    assert_eq!(engine.live_workers(), 0);
    #[cfg(unix)]
    assert!(!process_exists(pid));
    let _ = pid;
    let err = task.await.unwrap().unwrap_err();
    assert!(matches!(err, ScriptError::ShutDown), "{err:?}");
}

#[tokio::test]
async fn a_missing_interpreter_is_a_script_error_not_a_panic() {
    let engine = PythonEngine::builder()
        .interpreter("sc-script-no-such-python", Vec::<&str>::new())
        .project_dir(env!("CARGO_MANIFEST_DIR"))
        .build()
        .unwrap();
    let err = run_text(&engine, "result = [{}]").await.unwrap_err();
    assert!(
        matches!(&err, ScriptError::Script { message } if message.contains("cannot start")),
        "{err:?}"
    );
    assert_eq!(engine.live_workers(), 0);
    engine.shutdown().await;
}

#[test]
fn the_builder_rejects_an_undeclared_pool() {
    let err = PythonEngine::builder()
        .endpoint("t.x", EndpointMode::Named("missing".into()))
        .build()
        .unwrap_err();
    assert!(
        matches!(err, ScriptError::InvalidArgument { .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn the_result_must_be_a_list_of_exactly_one_object() {
    require_python!();
    let engine = engine(1);
    for text in [
        "result = {'a': 1}",
        "result = [{}, {}]",
        "result = []",
        "result = [1]",
        "pass",
    ] {
        let err = run_text(&engine, text).await.unwrap_err();
        assert!(
            matches!(&err, ScriptError::Script { message } if message.contains("exactly one object")),
            "{text}: {err:?}"
        );
    }
    assert_eq!(
        engine.spawned_workers(),
        1,
        "a bad shape does not cost the worker"
    );
    engine.shutdown().await;
}
