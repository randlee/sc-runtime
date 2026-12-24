# Phase l, wave 2 design: sc-script core

Prototype branch `scratch/phase-l-wave-2-core`, stacked on wave 1. Commits:
486a547 (monty-invoke re-exports), 95845eb (sc-script crate), 7c8140b (boundary
manifests). Gates run: `cargo fmt --all --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo test -p sc-script` (5 unit, 15 integration,
2 doc; integration suite 25/25 repeated runs), `sc-lint lint sc-boundary` (0 findings).
Not run: sc-lint line-count/function-length budgets, cargo-deny, Windows check.
Measured size: src 2538, tests 745 lines (crate about 3380 with manifests).

Records: REQ-SCR-0001..0014, REQ-STO-0104, ADR-RUN-0004, ADR-RUN-0034,
NFR-RUN-0002, rulings R2, R4, R15, R17, R20, R21.

## Public API (binding)

```rust
// error.rs
#[non_exhaustive] #[derive(Clone, Debug)]
pub enum ScriptError { AccessDenied { operation: String }, ConfigDenied { key: String, access: ConfigAccess },
  TimeoutExceedsMax { requested: Duration, max: Duration }, Timeout, Cancelled, ShutDown,
  NoEngine { kind: &'static str }, DuplicateEndpoint { name: String }, InvalidArgument { message: String },
  NotFound { what: &'static str, name: String }, Storage(StorageError), Script { message: String },
  Source { path: String, message: String }, Host { message: String }, Response { message: String } }

// host.rs
pub type Row = BTreeMap<String, StorageValue>;
#[derive(Default)] pub enum ConfigAccess { #[default] None, Read, ReadWrite }
pub enum ReadOp { Get { table: String, key: Vec<StorageValue> }, Select { table: String, query: Query }, Count { table: String, filter: Filter } }
pub enum ReadReply { Row(Option<Row>), Rows(Vec<Row>), Count(u64) }
pub enum Step { Insert { table: String, row: Row }, Upsert { table: String, row: Row },
  Delete { table: String, key: Vec<StorageValue> }, DeleteWhere { table: String, filter: Filter },
  Query { name: String, params: Value } }                                   // R20: typed CRUD + named WRITE
pub enum StepOutcome { Inserted(Vec<StorageValue>), Upserted, Deleted(bool), DeletedWhere(u64), Query(Value) }
pub struct ConfigEntry { pub value: Value, pub secret: bool }
#[derive(Default)] pub struct CallInfo { pub request_id: Option<CorrelationId>, pub trace: Option<TraceContext> }
pub struct CallContext { pub endpoint: &'static str, pub request_id: Option<CorrelationId>, pub trace: Option<TraceContext>,
  pub access: AccessMode, pub config: ConfigAccess, pub secrets: bool }

#[async_trait] pub trait ScriptHost: Send + Sync {
  async fn read(&self, ctx: &CallContext, store: &str, op: ReadOp) -> Result<ReadReply, ScriptError>;
  async fn query(&self, ctx: &CallContext, store: &str, name: &str, params: &Value) -> Result<Value, ScriptError>;
  async fn transaction(&self, ctx: &CallContext, store: &str, steps: Vec<Step>) -> Result<Vec<StepOutcome>, ScriptError>;
  async fn config_get(&self, ctx: &CallContext, key: &str) -> Result<Option<ConfigEntry>, ScriptError>;
  async fn config_set(&self, ctx: &CallContext, key: &str, value: Value) -> Result<(), ScriptError>;
  async fn log(&self, ctx: &CallContext, level: Level, message: &str, fields: Map<String, Value>) -> Result<(), ScriptError>;
}
pub fn log_event(log: &dyn CanonicalLog, ctx: &CallContext, level: Level, message: &str, fields: Map<String, Value>) -> Result<(), ScriptError>;
pub const METHODS: [&str; 9]; // store_get store_select store_count query transaction config_get config_set log trace_context

#[derive(Clone, Debug)] pub struct GuardedHost;
impl GuardedHost {
  pub fn new(host: Arc<dyn ScriptHost>, ctx: CallContext) -> Self;  pub fn context(&self) -> &CallContext;
  pub async fn read(&self, store: &str, op: ReadOp) -> Result<ReadReply, ScriptError>;
  pub async fn query(&self, store: &str, name: &str, params: &Value) -> Result<Value, ScriptError>;
  pub async fn transaction(&self, store: &str, steps: Vec<Step>) -> Result<Vec<StepOutcome>, ScriptError>;
  pub async fn config_get(&self, key: &str) -> Result<Option<Value>, ScriptError>;
  pub async fn config_set(&self, key: &str, value: Value) -> Result<(), ScriptError>;
  pub async fn log(&self, level: Level, message: &str, fields: Map<String, Value>) -> Result<(), ScriptError>;
  pub fn trace_context(&self) -> Value;
  pub async fn dispatch(&self, method: &str, params: Value) -> Result<Value, ScriptError>; // single JSON entry, Monty + Python
}

// endpoint.rs
pub const DEFAULT_TIMEOUT: Duration;            // 10 s
pub const DEFAULT_CONCURRENCY: NonZeroUsize;    // 4
pub enum ScriptKind { Monty, Python }
pub struct Script; impl Script { pub fn monty(p: impl Into<PathBuf>) -> Self; pub fn python(p: impl Into<PathBuf>) -> Self;
  pub fn kind(&self) -> ScriptKind; pub fn path(&self) -> &Path }
pub struct ScriptSource { pub path: PathBuf, pub text: String, pub hash: [u8; 32] }
pub struct ScriptEndpoint<Req, Resp>;           // R21 descriptor
impl<Req, Resp> ScriptEndpoint<Req, Resp> {
  pub fn new(name: OpName, script: Script) -> Self; // read-only, Surfaces::ALL, 10 s, cap 4, config None, no secrets
  pub fn access(self, AccessMode) -> Self; pub fn timeout(self, Duration) -> Self; pub fn surfaces(self, Surfaces) -> Self;
  pub fn config_access(self, ConfigAccess) -> Self; pub fn secrets(self, bool) -> Self; pub fn concurrency(self, NonZeroUsize) -> Self;
  pub fn name(&self) -> OpName; pub fn script(&self) -> &Script; pub fn access_mode(&self) -> AccessMode;
  pub fn call_timeout(&self) -> Duration; pub fn surfaces_value(&self) -> Surfaces;
}
pub struct Timing { pub endpoint: &'static str, pub elapsed: Duration, pub ok: bool }
pub struct EngineCall { pub endpoint: &'static str, pub source: Arc<ScriptSource>, pub input: Value,
  pub host: GuardedHost, pub timeout: Duration, pub cancel: CancellationToken }
#[async_trait] pub trait ScriptEngine: Send + Sync {
  async fn run(&self, call: EngineCall) -> Result<Value, ScriptError>;  async fn shutdown(&self) {} }
pub struct RuntimeBuilder; impl RuntimeBuilder {
  pub fn new(host: Arc<dyn ScriptHost>) -> Self; pub fn reload(self, bool) -> Self;
  pub fn python_engine(self, Arc<dyn ScriptEngine>) -> Self; pub fn on_timing(self, impl Fn(&Timing) + Send + Sync + 'static) -> Self;
  pub fn build(self) -> Result<ScriptRuntime, ScriptError> }
#[derive(Clone, Debug)] pub struct ScriptRuntime; impl ScriptRuntime {
  pub fn register<Req, Resp>(&self, ep: ScriptEndpoint<Req, Resp>, max_timeout: Duration) -> Result<ScriptHandle<Req, Resp>, ScriptError>;
  pub async fn shutdown(&self) }
pub struct ScriptHandle<Req, Resp>;
impl<Req: Serialize, Resp: DeserializeOwned> ScriptHandle<Req, Resp> { pub async fn call(&self, req: &Req, info: CallInfo) -> Result<Resp, ScriptError> }
impl<Req, Resp> ScriptHandle<Req, Resp> { pub fn name(&self) -> &'static str; pub fn queued(&self) -> usize }

// monty.rs
pub struct MontyEngine; impl MontyEngine { pub fn new() -> Result<Self, ScriptError> } // impl ScriptEngine

// testing.rs (always compiled, REQ-SCR-0010)
pub struct MemoryHost; // Clone, Debug, Default, impl ScriptHost
impl MemoryHost { pub fn new() -> Self; pub fn table(self, store: &str, table: &str, key: &[&str]) -> Self;
  pub fn stub_query(self, store: &str, name: &str, result: Value) -> Self; pub fn config(self, key: &str, value: Value) -> Self;
  pub fn secret(self, key: &str, value: Value) -> Self; pub fn rows(&self, store: &str, table: &str) -> Vec<Row>;
  pub fn config_value(&self, key: &str) -> Option<Value>; pub fn events(&self) -> Vec<LogEvent> }
pub struct Case { pub name: &'static str, pub method: &'static str, pub params: Value, pub expect: Value }
pub fn case_host() -> MemoryHost;  pub fn case_table() -> Vec<Case>;
pub async fn run_cases(host: &GuardedHost, cases: &[Case]) -> Result<(), String>;
```

monty-invoke additionally re-exports `Invoker, Job, JobKind, Output` (ADR-RUN-0034 forbids
an sc-script → sc-invoke edge); this lands in the monty-async track of wave 2's core bead.

## Settled choices (binding; two devs must not differ)

- Host trait is dynamic (store name, table name, `Row`); the consumer maps names to typed
  `Reader<T>`. Enforcement lives only in `GuardedHost`: `transaction` refused in read-only
  (R20); `config_set` checks mode (AccessDenied) before level (ConfigDenied); secrets redacted
  by the wrapper unless the endpoint opts in.
- JSON vocabulary shared with Python: the nine `METHODS`, one object param each; filter terms
  `{col, op, value}`, order `[[col, "asc"|"desc"]]`; blob = byte array; bool stored 0/1.
  Wave 3 maps JSON-RPC onto `GuardedHost::dispatch` and adds nothing else.
- Script result: a list of exactly one object, decoded as `Resp`; a bare dict is `ScriptError::Script`.
- Registration reads the file eagerly; missing file, duplicate name, timeout > max (R15),
  zero timeout, and Python without an engine all fail at registration and register nothing.
- Entry point `RuntimeBuilder::new` (a `ScriptRuntime::builder` creates a boundary cycle).
- Each call runs on a `TaskTracker` task; drop of the caller future cancels a child token.
  The runtime enforces the deadline for both engines; permit wait counts against it.
  Shutdown closes the registry under the spawn mutex, cancels, waits the tracker, then calls
  `ScriptEngine::shutdown` on each engine; in-flight calls end `ShutDown` (REQ-SCR-0014).
- One `MontyInvoker` serves all endpoints; a call id in the invocation env selects the call's
  `GuardedHost`; compile cache keyed by content hash. Hot reload: re-read at call start when
  on, swap only on SHA-256 change; default on in debug, off in release.
- Timing: `on_timing` callback, tokio clock, emitted for failures too; no metrics dependency.
- A host error aborts the script (Monty cannot catch it); state this in the crate docs.
- The shared case table has no named-query case (R2); stubbing is `MemoryHost::stub_query`.
- Memory host: transactions on a copy swapped on success; single integer key generated on
  insert; `like` supports `%` only; duplicate insert is a constraint `StorageError`.

## Rulings on prototype findings (applied to the cut)

- W2-F1 (monty-invoke mixed clocks): wave-1 monty-async bead arms the host-call deadline from
  `tokio::time::Instant` only. Test: paused time, assert elapsed ≥ job timeout.
- W2-F2 (`AccessMode` behind `server`): wave-1 command bead moves `AccessMode` out of the
  `server` feature; sc-script depends on sc-command without `server`.
- W2-F3 (`testing` pulled sc-command `test-util` into production): `MemoryHost` records
  `LogEvent`s in its own buffer; sc-script takes no `test-util` dependency.
- Files: the core bead may split `host.rs` into `host.rs` + `guard.rs` and `endpoint.rs`
  into `endpoint.rs` + `runtime.rs` to meet the line-count budget; no shared-crate moves.
- Core bead also delivers docs/api/sc-script.txt, the public-api.yml entry, the release
  input entry, and `cargo package --list -p sc-script` evidence (left out of the prototype).
