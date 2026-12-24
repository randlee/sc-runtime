//! Deterministic tests of the runtime over the Monty engine: no sleeps; time is
//! paused or never involved, and blocking points are controlled with gates.

use sc_command::{AccessMode, OpName};
use sc_observability_types::{CorrelationId, Level, SpanId, TraceContext, TraceId};
use sc_script::testing::{MemoryHost, case_host};
use sc_script::{
    CallContext, CallInfo, ConfigAccess, ConfigEntry, EngineCall, ReadOp, ReadReply,
    RuntimeBuilder, Script, ScriptEndpoint, ScriptEngine, ScriptError, ScriptHandle, ScriptHost,
    ScriptRuntime, Step, StepOutcome, Timing,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::{Notify, Semaphore, mpsc};

const MAX: Duration = Duration::from_secs(30);

fn op(name: &'static str) -> OpName {
    OpName::new(name).expect("valid op name")
}

/// Writes a script under the target tmp dir; `name` keeps tests apart.
fn script_file(name: &str, text: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sc-script");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.py"));
    std::fs::write(&path, text).unwrap();
    path
}

fn runtime(host: &MemoryHost, reload: bool) -> ScriptRuntime {
    RuntimeBuilder::new(Arc::new(host.clone()))
        .reload(reload)
        .build()
        .unwrap()
}

type Handle = ScriptHandle<Value, Value>;

fn endpoint(name: &'static str, file: &str, text: &str) -> ScriptEndpoint<Value, Value> {
    ScriptEndpoint::new(op(name), Script::monty(script_file(file, text)))
}

fn handle(rt: &ScriptRuntime, endpoint: ScriptEndpoint<Value, Value>) -> Handle {
    rt.register(endpoint, MAX).unwrap()
}

async fn call(handle: &Handle) -> Result<Value, ScriptError> {
    handle.call(&json!({}), CallInfo::default()).await
}

const INSERT: &str = "transaction({'store': 'main', 'steps': [\
    {'op': 'insert', 'table': 'widgets', 'row': {'name': input['name'], 'qty': 1}}]})";

#[tokio::test]
async fn crud_round_trip_through_a_script_on_a_named_store() {
    let host = case_host();
    let rt = runtime(&host, false);
    let create = handle(
        &rt,
        endpoint(
            "widget.create",
            "crud_create",
            &format!(
                "w = {INSERT}\n\
                 row = store_get({{'store': 'main', 'table': 'widgets', 'key': w[0]['key']}})\n\
                 [{{'id': row['id'], 'name': row['name']}}]"
            ),
        )
        .access(AccessMode::ReadWrite),
    );
    let made = create
        .call(&json!({"name": "gear"}), CallInfo::default())
        .await
        .unwrap();
    assert_eq!(made, json!({"id": 1, "name": "gear"}));

    let update = handle(
        &rt,
        endpoint(
            "widget.update",
            "crud_update",
            "transaction({'store': 'main', 'steps': [\
             {'op': 'upsert', 'table': 'widgets', 'row': {'id': 1, 'name': 'gear', 'qty': 8}},\
             {'op': 'insert', 'table': 'widgets', 'row': {'name': 'cog', 'qty': 2}}]})\n\
             [{'n': store_count({'store': 'main', 'table': 'widgets'})}]",
        )
        .access(AccessMode::ReadWrite),
    );
    assert_eq!(call(&update).await.unwrap(), json!({"n": 2}));

    let list = handle(
        &rt,
        endpoint(
            "widget.list",
            "crud_list",
            "[{'rows': store_select({'store': 'main', 'table': 'widgets',\
              'filter': [{'col': 'qty', 'op': 'gt', 'value': 1}], 'order': [['qty', 'asc']]})}]",
        ),
    );
    let rows = call(&list).await.unwrap();
    assert_eq!(rows["rows"][0]["name"], "cog");
    assert_eq!(rows["rows"][1]["qty"], 8);

    let delete = handle(
        &rt,
        endpoint(
            "widget.delete",
            "crud_delete",
            "[{'r': transaction({'store': 'main', 'steps': [\
             {'op': 'delete', 'table': 'widgets', 'key': [1]},\
             {'op': 'delete_where', 'table': 'widgets', 'filter': [{'col': 'qty', 'op': 'lt', 'value': 5}]}]})}]",
        )
        .access(AccessMode::ReadWrite),
    );
    assert_eq!(
        call(&delete).await.unwrap(),
        json!({"r": [{"op": "delete", "deleted": true}, {"op": "delete_where", "count": 1}]})
    );
    assert!(host.rows("main", "widgets").is_empty());
}

#[derive(Serialize)]
struct CountReq {
    table: String,
}
#[derive(Debug, Deserialize, PartialEq)]
struct CountResp {
    count: u64,
}

#[tokio::test]
async fn typed_request_and_response_and_decode_failures() {
    let host = case_host();
    let rt = runtime(&host, false);
    let file = script_file(
        "typed",
        "[{'count': store_count({'store': 'main', 'table': input['table']})}]",
    );
    let typed: ScriptHandle<CountReq, CountResp> = rt
        .register(
            ScriptEndpoint::new(op("widget.count"), Script::monty(file)),
            MAX,
        )
        .unwrap();
    let req = CountReq {
        table: "widgets".into(),
    };
    assert_eq!(
        typed.call(&req, CallInfo::default()).await.unwrap(),
        CountResp { count: 0 }
    );

    let bad_resp = handle(
        &rt,
        endpoint("widget.shape", "shape", "[{'count': 'many'}]"),
    );
    let wrong: ScriptHandle<Value, CountResp> = rt
        .register(
            ScriptEndpoint::new(
                op("widget.wrong"),
                Script::monty(script_file("wrong", "[{'count': 'many'}]")),
            ),
            MAX,
        )
        .unwrap();
    assert!(matches!(
        wrong.call(&json!({}), CallInfo::default()).await,
        Err(ScriptError::Response { .. })
    ));
    assert_eq!(call(&bad_resp).await.unwrap(), json!({"count": "many"}));

    let not_list = handle(&rt, endpoint("widget.list_less", "not_list", "{'a': 1}"));
    assert!(matches!(
        call(&not_list).await,
        Err(ScriptError::Script { .. })
    ));
    let syntax = handle(&rt, endpoint("widget.syntax", "syntax", "def ("));
    assert!(matches!(
        call(&syntax).await,
        Err(ScriptError::Script { .. })
    ));
    let unknown_table = handle(
        &rt,
        endpoint(
            "widget.nowhere",
            "nowhere",
            "[{'n': store_count({'store': 'main', 'table': 'nope'})}]",
        ),
    );
    assert!(matches!(
        call(&unknown_table).await,
        Err(ScriptError::NotFound { what: "table", .. })
    ));
}

#[tokio::test]
async fn read_only_calls_get_typed_errors_on_writes_and_keep_reading() {
    let host = case_host().config("k", json!(1));
    let rt = runtime(&host, false);
    // Registered without an access mode: read-only.
    let insert = handle(
        &rt,
        endpoint("ro.insert", "ro_insert", &format!("{INSERT}\n[{{}}]")),
    );
    let err = insert
        .call(&json!({"name": "x"}), CallInfo::default())
        .await
        .unwrap_err();
    assert!(matches!(&err, ScriptError::AccessDenied { operation } if operation == "transaction"));

    let named_write = handle(
        &rt,
        endpoint(
            "ro.query",
            "ro_query",
            "transaction({'store': 'main', 'steps': [{'op': 'query', 'name': 'bump'}]})\n[{}]",
        ),
    );
    assert!(matches!(
        call(&named_write).await,
        Err(ScriptError::AccessDenied { .. })
    ));

    // Even at config level read-write, a read-only call cannot set config.
    let set = handle(
        &rt,
        endpoint(
            "ro.config_set",
            "ro_set",
            "config_set({'key': 'k', 'value': 2})\n[{}]",
        )
        .config_access(ConfigAccess::ReadWrite),
    );
    let err = call(&set).await.unwrap_err();
    assert!(matches!(&err, ScriptError::AccessDenied { operation } if operation == "config_set"));

    let reads = handle(
        &rt,
        endpoint(
            "ro.reads",
            "ro_reads",
            "[{'n': store_count({'store': 'main', 'table': 'widgets'}), 'k': config_get({'key': 'k'})}]",
        )
        .config_access(ConfigAccess::Read),
    );
    assert_eq!(call(&reads).await.unwrap(), json!({"n": 0, "k": 1}));
    assert!(host.rows("main", "widgets").is_empty());
    assert_eq!(host.config_value("k"), Some(json!(1)));
}

#[tokio::test]
async fn named_read_queries_run_outside_a_transaction_with_a_stubbed_result() {
    let host = case_host().stub_query("main", "top", json!([{"name": "gear"}]));
    let rt = runtime(&host, false);
    let top = handle(
        &rt,
        endpoint(
            "q.top",
            "q_top",
            "[{'top': query({'store': 'main', 'name': 'top', 'params': {'n': 1}})}]",
        ),
    );
    assert_eq!(
        call(&top).await.unwrap(),
        json!({"top": [{"name": "gear"}]})
    );
}

#[tokio::test]
async fn config_levels_secrets_and_a_set_seen_by_another_endpoint() {
    let host = case_host().secret("token", json!("s3cret"));
    let rt = runtime(&host, false);
    let get = |name: &'static str, file: &str, level| {
        handle(
            &rt,
            endpoint(name, file, "[{'v': config_get({'key': input['key']})}]").config_access(level),
        )
    };
    let none = get("cfg.none", "cfg_none", ConfigAccess::None);
    let read = get("cfg.read", "cfg_read", ConfigAccess::Read);
    let key = |k: &str| json!({"key": k});
    let err = none
        .call(&key("greeting"), CallInfo::default())
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        ScriptError::ConfigDenied {
            access: ConfigAccess::None,
            ..
        }
    ));
    assert_eq!(
        read.call(&key("greeting"), CallInfo::default())
            .await
            .unwrap(),
        json!({"v": "hello"})
    );
    // No secrets opt-in: no value comes back.
    assert_eq!(
        read.call(&key("token"), CallInfo::default()).await.unwrap(),
        json!({"v": null})
    );
    let opted = handle(
        &rt,
        endpoint(
            "cfg.secret",
            "cfg_secret",
            "[{'v': config_get({'key': 'token'})}]",
        )
        .config_access(ConfigAccess::Read)
        .secrets(true),
    );
    assert_eq!(call(&opted).await.unwrap(), json!({"v": "s3cret"}));

    let set = |level| {
        let (name, file) = match level {
            ConfigAccess::Read => ("cfg.set_read", "cfg_set_read"),
            _ => ("cfg.set_rw", "cfg_set_rw"),
        };
        handle(
            &rt,
            endpoint(
                name,
                file,
                "config_set({'key': 'greeting', 'value': 'hi'})\n[{}]",
            )
            .access(AccessMode::ReadWrite)
            .config_access(level),
        )
    };
    let denied = call(&set(ConfigAccess::Read)).await.unwrap_err();
    assert!(matches!(
        denied,
        ScriptError::ConfigDenied {
            access: ConfigAccess::Read,
            ..
        }
    ));
    assert_eq!(host.config_value("greeting"), Some(json!("hello")));
    call(&set(ConfigAccess::ReadWrite)).await.unwrap();
    assert_eq!(host.config_value("greeting"), Some(json!("hi")));
    assert_eq!(
        read.call(&key("greeting"), CallInfo::default())
            .await
            .unwrap(),
        json!({"v": "hi"})
    );
}

#[tokio::test]
async fn log_lines_carry_the_request_id_and_trace_context() {
    let host = case_host();
    let rt = runtime(&host, false);
    let logs = handle(
        &rt,
        endpoint(
            "log.line",
            "log_line",
            "log({'level': 'warn', 'message': 'hello', 'fields': {'n': 1}})\n[{'trace': trace_context({})}]",
        ),
    );
    let trace_id = "0123456789abcdef0123456789abcdef";
    let info = CallInfo {
        request_id: Some(CorrelationId::new("req-42").unwrap()),
        trace: Some(TraceContext {
            trace_id: TraceId::new(trace_id).unwrap(),
            span_id: SpanId::new("0123456789abcdef").unwrap(),
            parent_span_id: None,
        }),
    };
    let reply = logs.call(&json!({}), info).await.unwrap();
    assert_eq!(reply["trace"]["trace_id"], trace_id);
    assert_eq!(reply["trace"]["request_id"], "req-42");
    let events = host.events();
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.message.as_deref(), Some("hello"));
    assert_eq!(event.level, Level::Warn);
    assert_eq!(
        event.request_id.as_ref().map(AsRef::<str>::as_ref),
        Some("req-42")
    );
    assert_eq!(
        event
            .trace
            .as_ref()
            .map(|t| AsRef::<str>::as_ref(&t.trace_id)),
        Some(trace_id)
    );
    assert_eq!(event.fields["endpoint"], "log.line");
    assert_eq!(event.fields["n"], 1);
}

#[tokio::test]
async fn registration_rejects_a_timeout_above_the_caller_maximum() {
    let rt = runtime(&case_host(), false);
    let make = |name: &'static str, timeout| endpoint(name, "reg", "[{}]").timeout(timeout);
    let over = rt.register(make("reg.over", MAX + Duration::from_nanos(1)), MAX);
    assert!(
        matches!(over, Err(ScriptError::TimeoutExceedsMax { requested, max })
        if requested == MAX + Duration::from_nanos(1) && max == MAX)
    );
    // Nothing was registered: the same name registers at the maximum.
    rt.register(make("reg.over", MAX), MAX).unwrap();
    assert!(matches!(
        rt.register(make("reg.over", MAX), MAX),
        Err(ScriptError::DuplicateEndpoint { .. })
    ));
    assert!(matches!(
        rt.register(make("reg.zero", Duration::ZERO), MAX),
        Err(ScriptError::InvalidArgument { .. })
    ));
    let python = ScriptEndpoint::<Value, Value>::new(op("reg.py"), Script::python("x.py"));
    assert!(matches!(
        rt.register(python, MAX),
        Err(ScriptError::NoEngine { kind: "python" })
    ));
    let missing =
        ScriptEndpoint::<Value, Value>::new(op("reg.missing"), Script::monty("/no/such.py"));
    assert!(matches!(
        rt.register(missing, MAX),
        Err(ScriptError::Source { .. })
    ));
}

#[tokio::test]
async fn hot_reload_follows_the_content_hash_only_when_enabled() {
    let host = case_host();
    let (on, off) = (runtime(&host, true), runtime(&host, false));
    let file = script_file("reload", "[{'v': 1}]");
    let register = |rt: &ScriptRuntime| {
        rt.register(
            ScriptEndpoint::<Value, Value>::new(op("reload.v"), Script::monty(file.clone())),
            MAX,
        )
        .unwrap()
    };
    let (with_reload, without_reload) = (register(&on), register(&off));
    assert_eq!(call(&with_reload).await.unwrap(), json!({"v": 1}));
    std::fs::write(&file, "[{'v': 2}]").unwrap();
    assert_eq!(call(&with_reload).await.unwrap(), json!({"v": 2}));
    assert_eq!(call(&without_reload).await.unwrap(), json!({"v": 1}));
    // Unchanged content keeps the loaded script.
    assert_eq!(call(&with_reload).await.unwrap(), json!({"v": 2}));
}

#[tokio::test]
async fn every_call_is_timed_with_its_endpoint_name() {
    let host = case_host();
    let (sink, mut timings) = mpsc::unbounded_channel::<Timing>();
    let rt = RuntimeBuilder::new(Arc::new(host))
        .reload(false)
        .on_timing(move |timing| {
            sink.send(timing.clone()).ok();
        })
        .build()
        .unwrap();
    let ok = handle(&rt, endpoint("timed.ok", "timed_ok", "[{}]"));
    let bad = handle(&rt, endpoint("timed.bad", "timed_bad", "def ("));
    call(&ok).await.unwrap();
    call(&bad).await.unwrap_err();
    let first = timings.recv().await.unwrap();
    assert_eq!((first.endpoint, first.ok), ("timed.ok", true));
    let second = timings.recv().await.unwrap();
    assert_eq!((second.endpoint, second.ok), ("timed.bad", false));
}

/// Delegates to a memory host except `config_get`, which signals that a call
/// reached the host and then never answers; `dropped` records that the host
/// future was abandoned.
struct StuckHost {
    inner: MemoryHost,
    started: Arc<Notify>,
    dropped: Arc<AtomicBool>,
}

struct Flag(Arc<AtomicBool>);
impl Drop for Flag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[async_trait::async_trait]
impl ScriptHost for StuckHost {
    async fn read(&self, c: &CallContext, s: &str, o: ReadOp) -> Result<ReadReply, ScriptError> {
        self.inner.read(c, s, o).await
    }
    async fn query(
        &self,
        c: &CallContext,
        s: &str,
        n: &str,
        p: &Value,
    ) -> Result<Value, ScriptError> {
        self.inner.query(c, s, n, p).await
    }
    async fn transaction(
        &self,
        c: &CallContext,
        s: &str,
        st: Vec<Step>,
    ) -> Result<Vec<StepOutcome>, ScriptError> {
        self.inner.transaction(c, s, st).await
    }
    async fn config_get(
        &self,
        _: &CallContext,
        _: &str,
    ) -> Result<Option<ConfigEntry>, ScriptError> {
        let _flag = Flag(self.dropped.clone());
        self.started.notify_one();
        std::future::pending().await
    }
    async fn config_set(&self, c: &CallContext, k: &str, v: Value) -> Result<(), ScriptError> {
        self.inner.config_set(c, k, v).await
    }
    async fn log(
        &self,
        c: &CallContext,
        l: Level,
        m: &str,
        f: Map<String, Value>,
    ) -> Result<(), ScriptError> {
        self.inner.log(c, l, m, f).await
    }
}

struct Stuck {
    rt: ScriptRuntime,
    started: Arc<Notify>,
    dropped: Arc<AtomicBool>,
    timings: mpsc::UnboundedReceiver<Timing>,
}

fn stuck(reload: bool) -> Stuck {
    let (started, dropped) = (Arc::new(Notify::new()), Arc::new(AtomicBool::new(false)));
    let host = StuckHost {
        inner: case_host(),
        started: started.clone(),
        dropped: dropped.clone(),
    };
    let (sink, timings) = mpsc::unbounded_channel();
    let rt = RuntimeBuilder::new(Arc::new(host))
        .reload(reload)
        .on_timing(move |timing| {
            sink.send(timing.clone()).ok();
        })
        .build()
        .unwrap();
    Stuck {
        rt,
        started,
        dropped,
        timings,
    }
}

fn stuck_endpoint(name: &'static str, file: &str) -> ScriptEndpoint<Value, Value> {
    endpoint(name, file, "[{'v': config_get({'key': 'k'})}]").config_access(ConfigAccess::Read)
}

#[tokio::test(start_paused = true)]
async fn a_call_past_its_timeout_is_stopped_with_a_timeout_error() {
    let mut s = stuck(false);
    let timeout = Duration::from_secs(5);
    let h = handle(
        &s.rt,
        stuck_endpoint("stuck.timeout", "stuck_timeout").timeout(timeout),
    );
    assert!(matches!(call(&h).await, Err(ScriptError::Timeout)));
    // The script did not run to completion: its host call was abandoned.
    assert!(s.dropped.load(Ordering::SeqCst));
    let timing = s.timings.recv().await.unwrap();
    // Elapsed is not asserted: monty-invoke arms its host-call timer from the
    // wall clock, so under paused tokio time it can fire a few ms before 5 s.
    assert_eq!((timing.endpoint, timing.ok), ("stuck.timeout", false));
}

#[tokio::test]
async fn dropping_the_call_future_cancels_the_script_at_its_host_call() {
    let mut s = stuck(false);
    let h = handle(&s.rt, stuck_endpoint("stuck.drop", "stuck_drop"));
    {
        let pending = call(&h);
        tokio::pin!(pending);
        tokio::select! {
            result = &mut pending => panic!("call finished: {result:?}"),
            () = s.started.notified() => {}
        }
        // `pending` is dropped here, as when the transport drops a handler.
    }
    // The call task ends only because the drop cancelled it.
    let timing = s.timings.recv().await.unwrap();
    assert!(!timing.ok);
    assert!(s.dropped.load(Ordering::SeqCst));
}

#[tokio::test]
async fn shutdown_returns_after_in_flight_calls_stop_and_later_calls_fail() {
    let s = stuck(false);
    let h = handle(&s.rt, stuck_endpoint("stuck.shutdown", "stuck_shutdown"));
    let in_flight = tokio::spawn({
        let h = h.clone();
        async move { call(&h).await }
    });
    s.started.notified().await;
    s.rt.shutdown().await;
    // Shutdown returned, so the call has already stopped.
    assert!(s.dropped.load(Ordering::SeqCst));
    assert!(matches!(
        in_flight.await.unwrap(),
        Err(ScriptError::ShutDown)
    ));
    assert!(matches!(call(&h).await, Err(ScriptError::ShutDown)));
    assert!(matches!(
        s.rt.register(endpoint("stuck.late", "stuck_late", "[{}]"), MAX),
        Err(ScriptError::ShutDown)
    ));
    s.rt.shutdown().await;
}

/// A pure-async engine for the seam: counts concurrent runs and waits on a
/// ticket gate the test controls.
struct GateEngine {
    entered: AtomicUsize,
    running: AtomicUsize,
    peak: AtomicUsize,
    shutdowns: AtomicUsize,
    gate: Semaphore,
    seen: Notify,
}

impl GateEngine {
    fn new() -> Self {
        Self {
            entered: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            shutdowns: AtomicUsize::new(0),
            gate: Semaphore::new(0),
            seen: Notify::new(),
        }
    }
}

#[async_trait::async_trait]
impl ScriptEngine for GateEngine {
    async fn run(&self, call: EngineCall) -> Result<Value, ScriptError> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        self.seen.notify_one();
        // An engine must stop promptly when the call is cancelled.
        let ticket = tokio::select! {
            () = call.cancel.cancelled() => {
                self.running.fetch_sub(1, Ordering::SeqCst);
                return Err(ScriptError::Cancelled);
            }
            ticket = self.gate.acquire() => ticket.unwrap(),
        };
        ticket.forget();
        self.running.fetch_sub(1, Ordering::SeqCst);
        Ok(json!({"engine": call.endpoint}))
    }
    async fn shutdown(&self) {
        self.shutdowns.fetch_add(1, Ordering::SeqCst);
    }
}

fn gated(cap: usize) -> (ScriptRuntime, Handle, Arc<GateEngine>) {
    let engine = Arc::new(GateEngine::new());
    let rt = RuntimeBuilder::new(Arc::new(case_host()))
        .reload(false)
        .python_engine(engine.clone())
        .build()
        .unwrap();
    let file = script_file("gate", "# python body");
    let h = rt
        .register(
            ScriptEndpoint::<Value, Value>::new(op("gate.run"), Script::python(file))
                .concurrency(NonZeroUsize::new(cap).unwrap()),
            MAX,
        )
        .unwrap();
    (rt, h, engine)
}

fn spawn_call(h: &Handle) -> tokio::task::JoinHandle<Result<Value, ScriptError>> {
    let h = h.clone();
    tokio::spawn(async move { call(&h).await })
}

#[tokio::test]
async fn a_cap_of_one_queues_the_second_call_until_the_first_finishes() {
    let (_rt, h, engine) = gated(1);
    let first = spawn_call(&h);
    engine.seen.notified().await;
    let second = spawn_call(&h);
    // Wait until the second call is either queued or (wrongly) running.
    while h.queued() == 0 && engine.entered.load(Ordering::SeqCst) < 2 {
        tokio::task::yield_now().await;
    }
    assert_eq!(h.queued(), 1);
    assert_eq!(engine.entered.load(Ordering::SeqCst), 1);
    engine.gate.add_permits(2);
    assert_eq!(first.await.unwrap().unwrap(), json!({"engine": "gate.run"}));
    second.await.unwrap().unwrap();
    assert_eq!(engine.peak.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_cap_of_two_runs_two_calls_at_once() {
    let (_rt, h, engine) = gated(2);
    let calls = [spawn_call(&h), spawn_call(&h)];
    engine.seen.notified().await;
    engine.seen.notified().await;
    assert_eq!(engine.running.load(Ordering::SeqCst), 2);
    engine.gate.add_permits(2);
    for c in calls {
        c.await.unwrap().unwrap();
    }
    assert_eq!(engine.peak.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn shutdown_stops_the_python_seam_engine_after_its_calls() {
    let (rt, h, engine) = gated(1);
    let in_flight = spawn_call(&h);
    engine.seen.notified().await;
    rt.shutdown().await;
    assert!(matches!(
        in_flight.await.unwrap(),
        Err(ScriptError::ShutDown)
    ));
    assert_eq!(engine.shutdowns.load(Ordering::SeqCst), 1);
    assert_eq!(engine.running.load(Ordering::SeqCst), 0);
}
