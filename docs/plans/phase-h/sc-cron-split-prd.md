# PRD: general invoke, thin cron, one storage contract (phase-h)

2026-12-06 · Rand Lee · Revision 3

Revision 3 applies the Hexide design review (H01–H21) and the scratch sketches (draft PRs #303, #304, #305 into `integrate/phase-h`):

- H02 (Rand, 6 Dec): sc-invoke, monty-invoke and sc-cron are async only. Only sc-storage keeps `sync` and `async` features.
- H01: section 5 links the records instead of repeating them.
- H03/H04: one exclusive transaction handle; the closure may be rerun on a write conflict.
- H05–H07: one `Filter` for select, count and delete; order and paging on reads only; one generated-key shape; raw SQL bound to the SQLite transaction.
- H08/H09: Monty caches bytecode per invoker and runs each call on a fresh heap; host functions receive the call's context and deadline.
- H10/H11: one termination path for timeout and cancel; output capped while draining; `Panicked` is Monty only.
- H12/H13: one run path for scheduled and triggered runs; a persisted `next_due_at` per schedule.
- H14/H15: one id conversion and one `Timestamp`; the schedule row limit is kept (now in ADR-RUN-0025), enforced with a generic count.
- H16–H21: logger boundary named; record-attribute coverage defined; hook benchmark criteria were still open in revision 3 and are now fixed by NFR-RUN-0101; public surface completed; measured sketch sizes; app-owned input enrichment.

Revision 3.1 (Rand, 6 Dec 14:10: records lock the public items to what the scratch code implements) corrects section 4 against the scratch heads #303 23b65e0, #304 b0ec454, #305 1dd4710 and #306 6857d94: derives and conversions, the `sc_command::observability::SharedCanonicalLog` path, `Cron<S>: Clone`, the `Filter`/`Query` accessors adapters read, `StorageValue::validate`, `SqliteTx` and the `sync` raw-SQL traits. Where scratch departs from a ruling (sc-cron on the old storage traits; sc-storage and sc-runtime-db-sqlite refusing both features at once), the record stands and the dev bead names the delta.

## 1. Goal

sc-runtime is a scaffolding toolkit of reusable crates following Hexide patterns, not a final application. Every crate here must be a general solution that any app (cron, `atm task` style hooks, future products) composes; no core runtime method calls the invoker.

This phase replaces three over-built areas with small general crates:

| Area | Today (sc-lint prod at f7712de) | Phase-h |
| --- | --- | --- |
| sc-cron + sc-cron-commands | 11,490 | sc-invoke + monty-invoke + sc-cron |
| sc-storage traits (async + blocking twins) | 682 | one `Reader` / `Writer` / `Transactional` set, `sync/` and `async/` |
| sc-runtime-db-sqlite | 3,922 (atm-core copy) | unchanged copy; adds a raw-SQL extension |

Backward compatibility with 0.5 is not required. Compatibility with atm-core is "in principle": the general API must exist; atm-core and beads-cache adapt their calls when they migrate. beads-cache's storage is replaced entirely, so its query breadth (select, count, insert, update, delete, upsert, IN, LIKE, ORDER BY, LIMIT, plus some JOIN/UNION/GROUP BY/triggers) must be expressible: the common set through the traits, the rest through raw SQL in the same transaction.

## 2. Rulings applied

Rows marked (rev 3) changed in this revision.

| Topic | Ruling |
| --- | --- |
| Compatibility | No 0.5 compatibility. atm-core compatible in principle. |
| Invoker purpose | General hook runner for any app; cron is one caller. |
| Hook input | One JSON value: stdin for process/Python, bound `input` for Monty (as atm-core does). |
| Hook output | `Result<Vec<serde_json::Value>, InvokeError>`: one JSON object per stdout line (Monty: the final expression's list). The caller parses them as actions, so hooks never call a CLI or HTTP. Output is capped at 64 KiB per stream while draining (rev 3). |
| Environment | A plain map passed into each invoke. The child gets that map; the daemon's environment is not inherited (OS-injected platform variables excepted, rev 3). The app supplies a function that builds it. |
| Secrets | Never logged; handled at app level (sc-observability's `RedactionPolicy`), not per feature. |
| Panics and crashes | A failed run is a normal result with an error kind and message. `Panicked` is Monty only; a process that crashes is `Exited` (rev 3). Running twice after a daemon crash is acceptable. |
| Overlap | Skip a due time while the previous run is still going. Queue and cancel-restart are not built now. |
| Downtime | After a restart, a schedule that missed one or more times runs once, driven by its persisted `next_due_at` (rev 3). |
| Shutdown | Cancel and join. |
| Enable/disable | Every schedule can be enabled and disabled. |
| Cron grammar | Same as atm-core: the `cron` crate, 6 or 7 fields (seconds first, optional year) or `@hourly`..`@yearly`. No jitter. |
| Cron output | Cron never stores hook output; it passes it to the app and logs it. It logs one run event to the app's canonical log when one is supplied: at `All` (default) every run with id, outcome kind, duration and the hook's output lines; at `Errors` only failed runs, with the error; at `Off` nothing (benchmarks run off) (rev 3; Rand: cron logs returned lines rather than storing them). The generated daemon injects its sc-observability logger with `with_log` at `All` by default; its configuration key `cron.log_level` takes `all` (default), `errors` or `off` (Rand, 6 Dec 16:09; key: arch-ai 2026-12-06). |
| Sync/async | (rev 3, Rand 6 Dec) sc-invoke, monty-invoke and sc-cron are async only. sc-storage keeps `sync` and `async` features with code in `sync/` and `async/`. |
| Storage traits | `Reader` for read-only access, `Writer: Reader` for editors, `Transactional` for atomic groups through one exclusive `Tx` handle. The same traits serve rusqlite and sqlx. |
| Records in code | Public storage traits, structs, enums, type aliases and free functions carry a `#[sc_lint(record(...))]` attribute naming their record; methods are covered by their type or trait (arch-ai 2026-12-06). |
| Raw SQL | Parameterized raw SQL on the SQLite transaction handle (rev 3). A Python wheel for it is a future customer's choice, not this phase. |
| Command admission | Authorizing process specs before storage is a future concern. |
| Monty | Compiled bytecode cached per invoker by source SHA-256; each call runs on a fresh heap; time limit through Monty's `ResourceLimits`; no dependency on upstream warm-call APIs; host functions the app registers (denied by default) (rev 3). |
| Schedule row limit | Kept (ADR-RUN-0025), enforced by a count in the insert's transaction (rev 3). |
| Performance | Across 11 controlled-host SQLite runs, the write median is at least 140,000/s and the transaction median at least 24,000/s, with zero transaction errors. Hook warm and cold medians meet the configured ceilings: Monty 0.5/0.25 ms, Python 3.11 and 3.15 60/60 ms, and bash 8/8 ms. |
| Name | `monty-invoke` (free on crates.io). |

No sync invoke, cron or Monty (H02). No realistic caller needs a sync invoker. A sync CLI that runs a Monty script uses upstream's `monty` binary (crate `monty-runtime`, `monty file.py` or `monty -c`) through `ProcessInvoker`.

## 3. Crate layout

Arrows point to dependencies.

```
                 Application (daemon)
     registers invokers, supplies env + output handling,
     maps command input before add
        /                  |                     \
       v                   v                      v
    sc-cron           sc-invoke <----------- monty-invoke --> monty
  table, loop,       Invoker, registry,       Monty invoker,
  6 commands         process + Python         bytecode cache, host fns
   |       \             ^
   |        +------------+
   v
 sc-storage  <-- sc-runtime-db-sqlite (rusqlite copy + raw SQL on Tx)
 Reader/Writer/   <-- template sqlx adapter
 Transactional
```

sc-cron and monty-invoke never depend on each other. sc-cron never names Monty. sc-cron's log receiver is `sc_command::observability::SharedCanonicalLog` (`crates/sc-command/src/observability.rs`), over its existing temporary `sc-command` edge (ADR-RUN-0017).

## 4. Public interfaces

Only these items are public. Everything else is private. sc-invoke, monty-invoke and sc-cron are async only. sc-storage has `async` (default) and `sync` features; the `sync` items mirror the `async` ones without `async`.

### sc-invoke

```rust
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct JobKind(/* private String: lowercase [a-z0-9-], 1..=32 */);
impl JobKind { pub fn new(name: &str) -> Result<Self, InvokeError>; pub fn as_str(&self) -> &str; }
impl TryFrom<String> for JobKind { type Error = InvokeError; /* JobKind::new */ }
impl From<JobKind> for String { /* ... */ }

/// A job: its kind, the kind-specific spec, and a time limit (1 ms ..= 24 h, checked at invoke).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job { pub kind: JobKind, pub spec: serde_json::Value, pub timeout: std::time::Duration }

/// The child's environment. The daemon's environment is not inherited.
pub type Env = std::collections::BTreeMap<String, String>;

/// Hook output: one JSON object per stdout line (Monty: the final expression's list).
pub type Output = Vec<serde_json::Value>;

/// Per-stream capture limit; streams are drained past it.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvokeError { pub kind: ErrorKind, pub message: String } // message capped at 4 KiB, UTF-8 safe
impl std::fmt::Display for InvokeError { /* "{kind:?}: {message}" */ }
impl std::error::Error for InvokeError {}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    InvalidSpec, UnknownKind, DuplicateKind, SpawnFailed,
    Exited { code: Option<i32> },   // process: non-zero exit; None = killed by a signal
    BadOutput { item: usize },      // 1-based stdout line or list element; 0 = the whole value
    Panicked,                       // Monty only: script exception or runtime panic
    TimedOut, Cancelled,
}

#[async_trait::async_trait]
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError>;
    async fn invoke(&self, job: &Job, input: &serde_json::Value, env: &Env,
                    cancel: tokio_util::sync::CancellationToken) -> Result<Output, InvokeError>;
}

#[derive(Default)]
pub struct Invokers { /* private */ }
impl Invokers {
    pub fn new() -> Self;
    /// Fails with DuplicateKind and keeps the first registration.
    pub fn register(&mut self, invoker: Box<dyn Invoker>) -> Result<(), InvokeError>;
    pub fn get(&self, kind: &JobKind) -> Option<&dyn Invoker>;
}

/// kind "process": spec = { argv: [String] (non-empty), cwd: Option<String> }.
pub struct ProcessInvoker;
/// kind "python": spec = { script, args, cwd, interpreter (default "python3") }; runs through ProcessInvoker.
pub struct PythonInvoker;
```

### monty-invoke

```rust
/// kind "monty": spec = { source: String }. `input` is bound as the script's `input`;
/// the script's final expression is its result, a list of dicts, which becomes `Output`.
pub struct MontyInvoker { /* private: limits, this instance's bytecode cache, host functions */ }
impl MontyInvoker {
    pub fn new(limits: monty_types::ResourceLimits) -> Self;
    /// Registers a function scripts may call by name; unregistered names are denied.
    /// An empty, non-identifier, `input` or already registered name is `InvalidSpec`.
    pub fn with_host_fn(self, name: &str, f: HostFn) -> Result<Self, InvokeError>;
}
/// What a host function knows about the call that reached it.
pub struct HostCtx<'a> { pub env: &'a sc_invoke::Env, pub deadline: std::time::Instant,
                         pub cancel: &'a tokio_util::sync::CancellationToken }
/// Synchronous and cooperative: a host function that blocks must honour `deadline` and `cancel` itself.
pub type HostFn = std::sync::Arc<dyn Fn(&HostCtx<'_>, serde_json::Value)
    -> Result<serde_json::Value, InvokeError> + Send + Sync>;
impl sc_invoke::Invoker for MontyInvoker { /* bytecode per source SHA-256 on this instance; fresh heap per call */ }
```

### sc-cron

```rust
pub type Timestamp = chrono::DateTime<chrono::Utc>;

/// Serializes as its text; deserializing re-parses it.
#[derive(Clone, Debug)]
pub struct CronExpr(/* private: the text and its cron::Schedule */);
impl CronExpr { pub fn parse(s: &str) -> Result<Self, CronError>; pub fn as_str(&self) -> &str; }
impl serde::Serialize for CronExpr { /* ... */ }
impl<'de> serde::Deserialize<'de> for CronExpr { /* CronExpr::parse */ }

/// The one conversion for ids arriving from CLI, HTTP or MCP; an unknown id is NotFound at use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScheduleId(/* private i64 */);
impl ScheduleId { pub fn get(&self) -> i64; }
impl From<i64> for ScheduleId { /* ... */ }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Schedule {
    pub id: ScheduleId, pub name: String, pub cron: CronExpr, pub job: sc_invoke::Job,
    pub input: serde_json::Value, pub enabled: bool, pub next_due_at: Timestamp,
    pub last_run_at: Option<Timestamp>, pub last_error: Option<sc_invoke::InvokeError>,
}
/// The schedule table: one row per schedule (REQ-CRON-0101); id is the generated key.
impl sc_storage::StorageRow for Schedule { const TABLE: &'static str = "sc_cron_schedules"; /* ... */ }
pub struct NewSchedule { pub name: String, pub cron: String, pub job: sc_invoke::Job, pub input: serde_json::Value }

#[derive(Debug)]
pub enum CronError { InvalidCron(String), Invoke(sc_invoke::InvokeError), NotFound(ScheduleId),
                     Storage(sc_storage::StorageError), LimitReached { limit: u64 } }
impl From<sc_storage::StorageError> for CronError { /* Storage */ }
impl From<sc_invoke::InvokeError> for CronError { /* Invoke */ }

/// What the application supplies to cron.
#[async_trait::async_trait]
pub trait CronApp: Send + Sync {
    /// The environment for one run of one schedule.
    fn env(&self, schedule: &Schedule) -> Result<sc_invoke::Env, sc_invoke::InvokeError>;
    /// The run's result; the app parses the output as actions.
    async fn on_result(&self, schedule: &Schedule, result: &Result<sc_invoke::Output, sc_invoke::InvokeError>);
}

#[derive(Clone, Copy)]
pub enum LogLevel { All, Errors, Off }

/// Cloning shares the storage, invokers, app, clock, log and in-progress runs.
pub struct Cron<S> { /* private */ }
impl<S> Clone for Cron<S> { /* ... */ }
impl<S: sc_storage::Writer<Schedule> + sc_storage::Transactional + 'static> Cron<S> {
    pub fn new(storage: S, invokers: std::sync::Arc<sc_invoke::Invokers>, app: std::sync::Arc<dyn CronApp>) -> Self;
    pub fn with_log(self, log: sc_command::observability::SharedCanonicalLog, level: LogLevel) -> Self;
    pub fn with_clock(self, clock: std::sync::Arc<dyn Clock>) -> Self;
    pub fn with_max_schedules(self, limit: std::num::NonZeroU64) -> Self;
    pub async fn add(&self, new: NewSchedule) -> Result<ScheduleId, CronError>;
    pub async fn list(&self) -> Result<Vec<Schedule>, CronError>;
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), CronError>;
    pub async fn set_enabled(&self, id: &ScheduleId, enabled: bool) -> Result<(), CronError>;
    pub async fn trigger(&self, id: &ScheduleId) -> Result<sc_invoke::Output, CronError>;
    pub async fn run(&self, cancel: tokio_util::sync::CancellationToken) -> Result<(), CronError>;
}

/// Wall-clock time and waiting; the default is the system clock. An app or test supplies its own (scratch tests keep a private manual clock).
#[async_trait::async_trait]
pub trait Clock: Send + Sync { fn now(&self) -> Timestamp; async fn sleep_until(&self, t: Timestamp); }
```

The six commands (add, list, remove, enable, disable, trigger) are these methods. The generated daemon passes its sc-observability canonical log to `with_log` at `LogLevel::All` unless its configuration selects `Errors` or `Off`. sc-command maps their results and errors to `Envelope`/`OpError`; the generated app registers them on CLI, HTTP and MCP. The generated app's add command maps the incoming input (adding the app's own data, PRD-CRON-6) before it builds `NewSchedule`; sc-cron stores `input` as given. `list` is unpaged; it is bounded by the schedule row limit, which the generated app sets (default 10, ADR-RUN-0025). One `run` loop owns a schedule table. The schema is the row's `StorageRow` table; the app creates it with the storage adapter, as for any table.

### sc-storage

```rust
pub trait StorageRow: Sized + Send + Sync + 'static {
    const TABLE: &'static str; const COLUMNS: &'static [&'static str]; const KEY_COLUMNS: &'static [&'static str];
    /// True when KEY_COLUMNS is one INTEGER column the database assigns on insert.
    const GENERATED_KEY: bool = false;
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError>;
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError>;
}
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum StorageValue { Null, Integer(i64), Real(f64), Text(String), Blob(Vec<u8>) }
impl StorageValue {
    /// STO.INVALID_VALUE for NaN, which SQLite would store as null.
    pub fn validate(&self) -> Result<(), StorageError>;
}
pub struct StorageError { /* unchanged; retryable() (REQ-STO-0004) */ }

/// eq, ne, lt, le, gt, ge, in, like, is_null, is_not_null; combined with AND.
#[derive(Clone, Debug, Default)]
pub struct Filter { /* private: (column, operator, values) terms */ }
impl Filter {
    pub fn all() -> Self;
    pub fn eq(self, col: &str, v: StorageValue) -> Self;   // also ne, lt, le, gt, ge, like
    pub fn r#in(self, col: &str, values: Vec<StorageValue>) -> Self;
    pub fn is_null(self, col: &str) -> Self;                // also is_not_null
    /// For adapters: (column, operator name, operands) in insertion order.
    pub fn terms(&self) -> impl Iterator<Item = (&str, &str, &[StorageValue])>;
    /// STO.COLUMN for a column not in T::COLUMNS; each operand passes StorageValue::validate.
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError>;
}
#[derive(Clone, Copy, Debug)]
pub enum Dir { Asc, Desc }
/// A Filter plus order, limit and offset. Reads only.
#[derive(Clone, Debug)]
pub struct Query { /* private */ }
impl Query {
    pub fn new(filter: Filter) -> Self;
    pub fn order(self, col: &str, dir: Dir) -> Self;
    pub fn limit(self, count: u64) -> Self;
    pub fn offset(self, count: u64) -> Self;
    /// For adapters.
    pub fn filter(&self) -> &Filter;
    pub fn ordering(&self) -> &[(String, Dir)];
    pub fn page(&self) -> (Option<u64>, u64);          // (limit, offset)
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError>;
}

// In the `async` feature every trait below is declared with #[async_trait::async_trait].
pub trait Reader<T: StorageRow>: Send + Sync {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    async fn select(&self, query: &Query) -> Result<Vec<T>, StorageError>;
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
}
pub trait Writer<T: StorageRow>: Reader<T> {
    /// Returns the assigned integer when T::GENERATED_KEY, else the row's own key values.
    async fn insert(&self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    async fn upsert(&self, row: &T) -> Result<(), StorageError>;
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
    async fn delete_where(&self, filter: &Filter) -> Result<u64, StorageError>;
}
/// An exclusive handle on one open transaction: the Writer operations for any row type.
pub trait Tx: Send {
    async fn get<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    async fn select<T: StorageRow>(&mut self, query: &Query) -> Result<Vec<T>, StorageError>;
    async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
    async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    async fn upsert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    async fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, StorageError>;
    async fn delete_where<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
}
/// Runs `f` in one transaction. On a write conflict the adapter rolls back and calls `f` again,
/// up to its documented attempt limit, then returns the conflict. `f` must have no effects outside `tx`.
pub trait Transactional: Send + Sync {
    type Tx: Tx;
    async fn transaction<R: Send, F>(&self, f: F) -> Result<R, StorageError>
    where F: for<'t> FnMut(&'t mut Self::Tx) -> futures::future::BoxFuture<'t, Result<R, StorageError>> + Send;
}
```

The `sync` feature has the same items without `async`; its closure is `FnMut(&mut Self::Tx) -> Result<R, StorageError>`. `Storage`, `StorageQuery`, `AtomicStorage`, `TransactionDriver`, `read_all` and the separate blocking traits are replaced by these.

### sc-runtime-db-sqlite (addition)

```rust
/// Parameterized raw SQL for what the traits do not cover (JOIN, UNION, GROUP BY, triggers, FTS).
/// Implemented for the SQLite `Tx`, so raw and typed operations share one transaction.
/// `async` feature: #[async_trait::async_trait]; `sync` feature: the same methods without `async`.
pub trait SqlReader { async fn query(&mut self, sql: &str, params: &[StorageValue]) -> Result<Vec<Vec<StorageValue>>, StorageError>; }
pub trait SqlWriter: SqlReader { async fn execute(&mut self, sql: &str, params: &[StorageValue]) -> Result<u64, StorageError>; }

/// The exclusive owned handle of one native SQLite transaction.
pub struct SqliteTx { /* private */ }
impl sc_storage::Tx for SqliteTx { /* ... */ }
impl SqlReader for SqliteTx { /* ... */ }
impl SqlWriter for SqliteTx { /* ... */ }
// The existing SharedDb is the SQLite adapter.
impl sc_storage::Transactional for SharedDb { type Tx = SqliteTx; /* documented attempt limit: 5 */ }
impl<T: sc_storage::StorageRow> sc_storage::Reader<T> for SharedDb { /* ... */ }
impl<T: sc_storage::StorageRow> sc_storage::Writer<T> for SharedDb { /* ... */ }
```

## 5. Records

The records are canonical; this section only lists them. All Proposed, owner arch-ai.

| Deliverable | Records | Outcome |
| --- | --- | --- |
| H1 sc-invoke | [REQ-INV-0001..0009](../../sc-invoke/requirements.md) | One object-safe invoker, registry, process and Python jobs with JSON in and bounded JSON lines out, explicit env, one termination path. |
| H2 monty-invoke | [REQ-MINV-0001..0005](../../monty-invoke/requirements.md) | Monty jobs through the same trait; bytecode cached per invoker, fresh heap, time limit, host functions with call context. |
| H3 sc-cron | [REQ-CRON-0101..0112](../../sc-cron/requirements.md), [ADR-RUN-0025](../../architecture.md) | Schedule rows, persisted next due time, one run path, app env and results, run logging, cancel and join, row limit. |
| H4 storage | [REQ-STO-0101..0105](../../sc-storage/requirements.md), [REQ-DBSQ-0101](../../sc-runtime-db-sqlite/requirements.md) | Reader/Writer/Tx/Transactional with Filter and Query; raw SQL on the SQLite Tx. |
| H5 record attributes | [REQ-STO-0106](../../sc-storage/requirements.md) | Public storage declarations name their record. |
| H6 benchmarks | [NFR-RUN-0101](../../requirements.md) | SQLite gate on release source; hook latency report. |
| H7 size gate | [NFR-RUN-0102](../../requirements.md) | Frozen budgets enforced in CI. |
| Decisions | [ADR-RUN-0025, ADR-RUN-0026](../../architecture.md) | Invocation split, async only; one storage contract with an exclusive replayable transaction. |

Acceptance tests use controlled inputs only: no sleeps, timing races or load.

## 6. Existing records

| Record | Action | Becomes |
| --- | --- | --- |
| REQ-CRON-0001 cron layered on sc-runtime | Keep | |
| REQ-CRON-0005 one error enum | Keep | |
| The three sc-cron-commands records | Deleted (Rand, 6 Dec 14:40: superseded and did not parse) | the crate is removed; commands are sc-cron methods |
| REQ-STO-0002 (row describes its table), 0004 (errors, `retryable()`), 0006 (conformance suite) | Keep | |
| PRD-CRON-1..6 | Keep | PRD-CRON-2 now reads `Writer<CronRow>`; PRD-CRON-6 is the `input` JSON, enriched by the app's add command |
| PRD-MONTY-2, -3 | Amend | monty-invoke depends on Monty; JSON at the invoke edge |
| PRD-MONTY-5 | Amend | bytecode cached in memory per invoker by SHA-256 (REQ-MINV-0002), no table |
| Every other superseded or retired record, the schedule-table, storage-store, bounded-query and no-database-client cron records, the four old storage-trait records, the SQLite-cron, row-limit and hook-environment ADRs, and the cron command projection and adapter records | Deleted (Rand, 6 Dec 16:09: "remove superceeded records, we want a single set of records that accurately describe the intended build") | REQ-CRON-0101, REQ-STO-0101..0105, ADR-RUN-0025 (now holding the row limit) |
| Six superseded records that did not parse (crontab strings, hook kinds, hook environment, env isolation, cooperative operation, command adapter) | Deleted (Rand, 6 Dec 14:40: "delete superceeded records that do not parse") | REQ-CRON-0102, REQ-INV-0001..0008, REQ-MINV-0001..0004, REQ-INV-0004, REQ-CRON-0109, REQ-CRON-0110, ADR-RUN-0025 |
| ADR-RUN-0023 one storage contract | Amend | ADR-RUN-0026 |
| ADR-RUN-0024 public API | Amend | new crate rows (sc-invoke, monty-invoke) and storage rows; note added when ADR-RUN-0024 lands (draft on `records/adr-run-0024-api-develop`) |

## 7. Size and footprint

The reduction comes from removing duplicated and unneeded machinery. The SQLite writer is an atm-core copy kept for performance and is not part of the reduction. Sketch counts are sc-lint production lines on the draft PRs into `integrate/phase-h`, zero exclusions. The sketches are partial (README and some records omitted, generated daemon wiring and the sqlx adapter not counted), so the numbers are not certified. Budgets stay estimates until Rand freezes them; a frozen budget is marked "(frozen)" in the Estimate column, and NFR-RUN-0102 gates only those.

**Frozen limits (Rand, 6 Dec 2026 14:40):** each crate's sc-lint limit is its expected optimal size, the rev-3 scratch measurement, plus 10-20% headroom (15% used), rounded up to the nearest 10. sc-cron 532 → 620 (frozen); sc-invoke 543 → 630 (frozen); monty-invoke 414 → 480 (frozen); sc-storage traits 303 → 350 (frozen); sc-runtime-db-sqlite 3,940 baseline + ~121 raw SQL → 4,080 (frozen; headroom on the delta only); sc-cron-commands 0 (removed). The Estimate column below carries them for NFR-RUN-0102.

| Crate | Today | Estimate | Sketch | Sketch notes |
| --- | --- | --- | --- | --- |
| sc-cron | 10,779 | 620 (frozen) | 532 (#305 1dd4710) | async only, real SQLite, persisted `next_due_at`; still on the old storage traits |
| sc-cron-commands | 711 | 0 (removed) | — | crate removed |
| sc-invoke | 0 | 630 (frozen) | 543 (#303 23b65e0) | async only |
| monty-invoke | 0 | 480 (frozen) | 414 (#304 b0ec454) | async only |
| sc-storage | 682 | 350 (frozen) | 303 (#306 6857d94) | 10 traits become `Reader`, `Writer`, `Tx`, `Transactional` per mode |
| sc-runtime-db-sqlite | 3,922 | 4,080 (frozen) | +875 (#306 6857d94) | 3,940 baseline; ~121 raw SQL; the rest of the sketch is an old/new trait bridge the plan removes |
| **Cron, invoke, Monty** | **11,490** | **1,730** | **1,489** | **−9,760 (−85%) at the limits** |
| **Storage traits** | **682** | **350** | **303** | **−332 at the limit** |

## 8. Open items

1. **sc-lint `record` directive.** `sc-lint-attributes` 0.8.9 has only boundary directives. REQ-STO-0106 (H5) depends on a `record("<ID>")` directive added in sc-lint first. Who takes it?
2. **Hook benchmark threshold (resolved).** NFR-RUN-0101 now requires warm and cold medians within the configured ceilings: Monty 0.5/0.25 ms, Python 3.11 and 3.15 60/60 ms, and bash 8/8 ms.
3. **Budget freeze.** Resolved (Rand, 6 Dec 2026 14:40): limits are the rev-3 scratch measurement + 10-20% headroom (15%), rounded up to 10; see section 7.
