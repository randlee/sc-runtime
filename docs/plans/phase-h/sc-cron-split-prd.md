# PRD: general invoke, thin cron, one storage contract (phase-h)

2026-12-06 · Rand Lee · Revision 2 (applies Rand's rulings of 6 Dec and apyr's review of 32 findings)

## 1. Goal

sc-runtime is a scaffolding toolkit of reusable crates following Hexide patterns, not a final application. Every crate here must be a general solution that any app (cron, `atm task` style hooks, future products) composes; no core runtime method calls the invoker.

This phase replaces three over-built areas with small general crates:

| Area | Today (sc-lint prod at f7712de) | Phase-h |
| --- | --- | --- |
| sc-cron + sc-cron-commands | 11,490 | sc-invoke + monty-invoke + sc-cron |
| sc-storage traits (async + blocking twins) | 682 | one `Reader` / `Writer` / `Transactional` set, `sync/` and `async/` |
| sc-runtime-db-sqlite | 3,922 (atm-core copy) | unchanged copy; adds a raw-SQL extension |

Backward compatibility with 0.5 is not required. Compatibility with atm-core is "in principle": the general API must exist; atm-core and beads-cache adapt their calls when they migrate. beads-cache's storage is replaced entirely, so its query breadth (select, count, insert, update, delete, upsert, IN, LIKE, ORDER BY, LIMIT, plus some JOIN/UNION/GROUP BY/triggers) must be expressible: the common set through the traits, the rest through extensions.

## 2. Rulings applied

| Topic | Ruling |
| --- | --- |
| Compatibility | No 0.5 compatibility. atm-core compatible in principle. |
| Invoker purpose | General hook runner for any app; cron is one caller. |
| Hook input | One JSON value: stdin for process/Python, bound `input` for Monty (as atm-core does). |
| Hook output | `Result<Vec<serde_json::Value>, InvokeError>`: one JSON object per stdout line (Monty: the returned list). The caller parses the lines as actions, so hooks never call a CLI or HTTP. |
| Environment | A plain map passed into each invoke. The child gets only that map, never the daemon's environment. The app supplies a function that builds it (for example from SQLite settings per repo or folder). |
| Secrets | Never logged; handled at app level (sc-observability's `RedactionPolicy`), not per feature. |
| Panics and crashes | A hook panic or crash is a normal failed run with an error id and message. Running twice after a daemon crash is acceptable. |
| Overlap | Skip a due time while the previous run is still going. Queue and cancel-restart are not built now. |
| Downtime | After a restart, a schedule that missed one or more times runs once. |
| Shutdown | Cancel and join. |
| Enable/disable | Every schedule can be enabled and disabled. |
| Cron grammar | Same as atm-core: the `cron` crate, 6 or 7 fields (seconds first, optional year) or `@hourly`..`@yearly`. No jitter. |
| Cron output | Cron does not store hook output. It passes it to the app and logs it through sc-observability when a logger is supplied. Logging defaults to all; the app can set errors-only or off (benchmarks run with off). |
| Sync/async | Feature flags, like reqwest's `blocking`. Flagged code lives in `sync/` and `async/` folders; shared logic is common where it costs no performance. |
| Storage traits | `Reader` for read-only access, `Writer: Reader` for editors, `Transactional` for atomic groups. Richer queries are extension traits or sqlx macros in extension crates. The same traits serve rusqlite and sqlx. |
| Records in code | Public storage items carry a `#[sc_lint(...)]` attribute naming their record. |
| Raw SQL | A parameterized raw-SQL extension on the SQLite crate. A Python wheel for it is a future customer's choice, not this phase. |
| Command admission | Authorizing process specs before storage is a future concern. |
| Monty | High performance is required: compiled scripts cached by source hash, warm interpreter reuse, and host functions the app registers (denied by default) for fast calls to other binaries. |
| Performance | Meet or exceed atm-core for SQLite and cron. The SQLite floor stays 46,000 writes/s until a valid final-source run supports more. |
| Name | `monty-invoke` (free on crates.io). |

## 3. Crate layout

Arrows point to dependencies.

```
                 Application (daemon)
     registers invokers, supplies env + output handling
        /                  |                     \
       v                   v                      v
    sc-cron           sc-invoke <----------- monty-invoke --> monty
  table, loop,       Invoker, registry,       Monty invoker,
  6 commands         process + Python         cache, host fns
   |       \             ^
   |        +------------+
   v
 sc-storage  <-- sc-runtime-db-sqlite (rusqlite copy + raw SQL ext)
 Reader/Writer/   <-- template sqlx adapter
 Transactional
```

sc-cron and monty-invoke never depend on each other. sc-cron never names Monty.

## 4. Public interfaces

Only these items are public. Everything else is private. Each crate has `async` (default) and `sync` features; the `sync` items mirror the `async` ones without `async`.

### sc-invoke

```rust
pub struct JobKind(/* private String: lowercase [a-z0-9-], 1..=32 */);
impl JobKind { pub fn new(name: &str) -> Result<Self, InvokeError>; pub fn as_str(&self) -> &str; }

/// A job: its kind, the kind-specific spec, and a time limit (1 ms ..= 24 h).
pub struct Job { pub kind: JobKind, pub spec: serde_json::Value, pub timeout: std::time::Duration }

/// The child's whole environment. Nothing is inherited from the daemon.
pub type Env = std::collections::BTreeMap<String, String>;

/// Hook output: one JSON object per stdout line (Monty: the returned list).
pub type Output = Vec<serde_json::Value>;

pub struct InvokeError { pub kind: ErrorKind, pub message: String } // message capped at 4 KiB, UTF-8 safe
pub enum ErrorKind {
    InvalidSpec, UnknownKind, DuplicateKind, SpawnFailed,
    Exited { code: Option<i32> },   // None = killed by a signal
    BadOutput { line: usize },      // a stdout line that is not a JSON object
    Panicked, TimedOut, Cancelled,
}

#[async_trait::async_trait]
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError>;
    async fn invoke(&self, job: &Job, input: &serde_json::Value, env: &Env,
                    cancel: tokio_util::sync::CancellationToken) -> Result<Output, InvokeError>;
}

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
/// the script returns a list of dicts, which becomes `Output`.
pub struct MontyInvoker { /* private: limits, compiled cache, host functions */ }
impl MontyInvoker {
    pub fn new(limits: monty_types::ResourceLimits) -> Self;
    /// Registers a function scripts may call by name; unregistered names are denied.
    pub fn with_host_fn(self, name: &str, f: HostFn) -> Result<Self, InvokeError>;
}
pub type HostFn = std::sync::Arc<dyn Fn(serde_json::Value) -> Result<serde_json::Value, InvokeError> + Send + Sync>;
impl sc_invoke::Invoker for MontyInvoker { /* compiled once per source SHA-256, reused across calls */ }
```

### sc-cron

```rust
pub struct CronExpr(/* private: cron::Schedule */);
impl CronExpr { pub fn parse(s: &str) -> Result<Self, CronError>; pub fn as_str(&self) -> &str; }

pub struct ScheduleId(/* private i64 */);
impl ScheduleId { pub fn get(&self) -> i64; }

pub struct Schedule {
    pub id: ScheduleId, pub name: String, pub cron: CronExpr, pub job: sc_invoke::Job,
    pub input: serde_json::Value, pub enabled: bool,
    pub last_run_at: Option<Timestamp>, pub last_error: Option<sc_invoke::InvokeError>,
}
pub struct NewSchedule { pub name: String, pub cron: String, pub job: sc_invoke::Job, pub input: serde_json::Value }

pub enum CronError { InvalidCron(String), Invoke(sc_invoke::InvokeError), NotFound(ScheduleId), Storage(sc_storage::StorageError) }

/// What the application supplies to cron.
#[async_trait::async_trait]
pub trait CronApp: Send + Sync {
    /// The environment for one run of one schedule.
    fn env(&self, schedule: &Schedule) -> Result<sc_invoke::Env, sc_invoke::InvokeError>;
    /// The run's result; the app parses the lines as actions.
    async fn on_result(&self, schedule: &Schedule, result: &Result<sc_invoke::Output, sc_invoke::InvokeError>);
}

pub enum LogLevel { All, Errors, Off }

pub struct Cron<S> { /* private */ }
impl<S: sc_storage::Writer<Schedule> + sc_storage::Transactional> Cron<S> {
    pub fn new(storage: S, invokers: std::sync::Arc<sc_invoke::Invokers>, app: std::sync::Arc<dyn CronApp>) -> Self;
    pub fn with_log(self, log: sc_command::SharedCanonicalLog, level: LogLevel) -> Self; // the app's sc-observability receiver
    pub fn with_clock(self, clock: std::sync::Arc<dyn Clock>) -> Self;
    pub async fn add(&self, new: NewSchedule) -> Result<ScheduleId, CronError>;
    pub async fn list(&self) -> Result<Vec<Schedule>, CronError>;
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), CronError>;
    pub async fn set_enabled(&self, id: &ScheduleId, enabled: bool) -> Result<(), CronError>;
    pub async fn trigger(&self, id: &ScheduleId) -> Result<sc_invoke::Output, CronError>;
    pub async fn run(&self, cancel: tokio_util::sync::CancellationToken) -> Result<(), CronError>;
}

/// Wall-clock time and waiting; the default is the system clock, tests use a manual clock (feature test-utils).
#[async_trait::async_trait]
pub trait Clock: Send + Sync { fn now(&self) -> Timestamp; async fn sleep_until(&self, t: Timestamp); }
```

The six commands (add, list, remove, enable, disable, trigger) are these methods. sc-command maps their results and errors to `Envelope`/`OpError`; the generated app registers them on CLI, HTTP and MCP. The schema is the row's `StorageRow` table; the app creates it with the storage adapter, as for any table.

### sc-storage

```rust
pub trait StorageRow: Sized + Send + Sync + 'static {   // unchanged
    const TABLE: &'static str; const COLUMNS: &'static [&'static str]; const KEY_COLUMNS: &'static [&'static str];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError>;
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError>;
}

/// filter (eq, ne, lt, le, gt, ge, in, like, is_null, is_not_null; AND), order, limit, offset.
pub struct Query { /* private */ }   // builder: Query::all().filter(..).order(..).limit(n).offset(n)

pub trait Reader<T: StorageRow>: Send + Sync {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    async fn select(&self, query: &Query) -> Result<Vec<T>, StorageError>;
    async fn count(&self, query: &Query) -> Result<u64, StorageError>;
}
pub trait Writer<T: StorageRow>: Reader<T> {
    /// Inserts a new row and returns its key (generated when the key column is auto).
    async fn insert(&self, row: &T) -> Result<Vec<StorageValue>, StorageError>;
    async fn upsert(&self, row: &T) -> Result<(), StorageError>;
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
    async fn delete_where(&self, query: &Query) -> Result<u64, StorageError>;
}
/// Runs a group of reads and writes atomically; the closure's handle implements Writer<T> for every row type.
pub trait Transactional: Send + Sync {
    async fn transaction<R>(&self, f: impl AsyncFnOnce(&mut Tx) -> Result<R, StorageError>) -> Result<R, StorageError>;
}
```

`Storage`, `StorageQuery`, `AtomicStorage`, `TransactionDriver`, `read_all` and the separate blocking traits are replaced by these three traits in `async/` and `sync/`.

### sc-runtime-db-sqlite (addition)

```rust
/// Parameterized raw SQL for queries the traits do not cover (JOIN, UNION, GROUP BY, triggers, FTS).
pub trait SqlReader { async fn query(&self, sql: &str, params: &[StorageValue]) -> Result<Vec<Vec<StorageValue>>, StorageError>; }
pub trait SqlWriter: SqlReader { async fn execute(&self, sql: &str, params: &[StorageValue]) -> Result<u64, StorageError>; }
```

## 5. Records

All Proposed, version 0.1.0, created 2026-12-06, owner arch-ai. One obligation per statement so judge-jev can score them. Acceptance tests use controlled inputs only: no sleeps, timing races or load.

### sc-invoke

**REQ-INV-0001: One Invoker trait runs every job kind.**
- MUST: `sc-invoke` MUST define the object-safe `Invoker` trait with `kind`, `validate` and `invoke`.
- Rationale: cron, task hooks and other callers run jobs through one interface.
- Accept: an external test crate holds a `ProcessInvoker` and a test invoker in one `Invokers` and calls each through `&dyn Invoker`.

**REQ-INV-0002: The registry holds one invoker per kind.**
- MUST: `Invokers::register` MUST return `DuplicateKind` when the kind is already registered and keep the first registration.
- MUST: `Invokers::get` MUST return `None` for an unregistered kind.
- Accept: a second `process` registration fails and `get` still returns the first; `get("missing")` is `None`.

**REQ-INV-0003: A hook receives one JSON input and returns JSON lines.**
- MUST: `ProcessInvoker` MUST write `input` to the child's stdin as one JSON document and close stdin.
- MUST: on exit code 0, `invoke` MUST return each non-empty stdout line parsed as a JSON object, in order.
- MUST: a stdout line that is not a JSON object MUST return `BadOutput` with its 1-based line number.
- Rationale: the caller acts on the lines directly; hooks never call a CLI or HTTP.
- Accept: a script echoing two objects returns both; a line `oops` returns `BadOutput { line: 1 }`.

**REQ-INV-0004: The child's environment is exactly the env passed in.**
- MUST: `ProcessInvoker` MUST start the child with only the variables in `env`.
- MUST NOT: `ProcessInvoker` MUST NOT pass any variable from the daemon's environment that is absent from `env`.
- Accept: with daemon variable `SECRET=x` set and `env = {A: "1"}`, a child running `env` prints only `A=1`.

**REQ-INV-0005: A process job runs its argv without a shell.**
- MUST: `ProcessInvoker` MUST start `argv[0]` with `argv[1..]` as arguments and `cwd` as working directory when given.
- MUST NOT: `ProcessInvoker` MUST NOT run the command through a shell.
- Accept: the argument `$(echo hi)` reaches the child as that literal string.

**REQ-INV-0006: A failed run is an error with an id and a message.**
- MUST: a non-zero exit MUST return `Exited { code }` with stderr as the message; a signal MUST return `Exited { code: None }`.
- MUST: a hook panic or interpreter crash MUST return `Panicked` with its message.
- MUST: every `message` MUST be at most 4,096 bytes and valid UTF-8.
- Accept: `exit 3` with stderr `bad` returns `Exited { code: Some(3) }` and `bad`; 10,000 bytes of stderr returns a 4,096-byte message.

**REQ-INV-0007: Timeout and cancel stop the whole process tree.**
- MUST: when `timeout` elapses, `invoke` MUST kill the job's process group (Unix) or job object (Windows), reap the child and return `TimedOut`.
- MUST: when `cancel` fires, `invoke` MUST do the same and return `Cancelled`.
- MUST: if the `invoke` future is dropped, the child's process group MUST still be killed.
- Accept: a helper that spawns a grandchild and then blocks on a pipe the test controls leaves no process after a cancel; driven by the test, not by elapsed time.

**REQ-INV-0008: Python runs through the process path.**
- MUST: `PythonInvoker` MUST run `interpreter script args...` through `ProcessInvoker`'s code path.
- Accept: a Python job that exits 2 returns `Exited { code: Some(2) }`.

**REQ-INV-0009: sc-invoke does not link Monty.**
- MUST NOT: `sc-invoke`'s normal, build and dev dependencies MUST NOT include the packages `monty`, `monty-types` or `monty-invoke` under any feature.
- Accept: `cargo tree -p sc-invoke --all-features -e normal,build,dev` lists none of them.

### monty-invoke

**REQ-MINV-0001: MontyInvoker runs Monty jobs through the Invoker trait.**
- MUST: `MontyInvoker` MUST implement `sc_invoke::Invoker` with kind `monty`, bind `input` as the script's `input`, and return the script's list of dicts as `Output`.
- MUST: a script error MUST return `Panicked` with the error text; a return value that is not a list of dicts MUST return `BadOutput`.
- Accept: `return [{"n": input["a"] + 1}]` with input `{a: 1}` returns `[{"n": 2}]`.

**REQ-MINV-0002: A script is compiled once per source.**
- MUST: `MontyInvoker` MUST compile a given source text at most once per process, keyed by its SHA-256, and reuse the compiled form for later calls.
- Rationale: Monty hooks are the fast path; recompiling on every call wastes it.
- Accept: 100 calls with the same source perform 1 compile, counted by a test hook.

**REQ-MINV-0003: Scripts call only registered host functions.**
- MUST: a script MUST be able to call a function registered with `with_host_fn` by name.
- MUST: a call to an unregistered name MUST fail the run with `InvalidSpec` naming the function.
- Accept: a registered `echo` returns its argument; calling `rm` fails with `InvalidSpec`.

**REQ-MINV-0004: Monty jobs honour timeout and cancel.**
- MUST: `MontyInvoker` MUST stop the interpreter at its next checkpoint after the timeout or cancel and return `TimedOut` or `Cancelled`.
- Accept: an infinite-loop script returns `Cancelled` after the test fires the token.

**REQ-MINV-0005: monty-invoke does not depend on sc-cron.**
- MUST NOT: `monty-invoke`'s dependencies MUST NOT include `sc-cron` under any feature.
- Accept: `cargo tree -p monty-invoke --all-features` lists no `sc-cron`.

### sc-cron

**REQ-CRON-0101: A schedule is one row in the app's database.**
- MUST: each schedule MUST be one `Schedule` row stored through `sc_storage::Writer<Schedule>`.
- MUST NOT: sc-cron MUST NOT depend on a database client crate.
- Accept: a schedule written with `add` and read back with `list` has the same field values, against the SQLite adapter and an in-memory test adapter.

**REQ-CRON-0102: add accepts atm-core's cron grammar and rejects anything else.**
- MUST: `add` MUST accept 6- or 7-field expressions (seconds first, optional year) and `@hourly`, `@daily`, `@weekly`, `@monthly`, `@yearly`.
- MUST: `add` MUST return `InvalidCron` for any other expression, including 5-field ones, and write no row.
- Accept: `0 */5 * * * *` succeeds; `*/5 * * * *` returns `InvalidCron` and `list` is unchanged.

**REQ-CRON-0103: add rejects a job no registered invoker accepts.**
- MUST: `add` MUST return `Invoke(UnknownKind)` when no invoker is registered for the job's kind, and write no row.
- MUST: `add` MUST return the invoker's `validate` error when validation fails, and write no row.
- Accept: with only `ProcessInvoker` registered, adding a `monty` job returns `UnknownKind`.

**REQ-CRON-0104: Every schedule can be listed, removed, enabled and disabled.**
- MUST: `list` MUST return every schedule ordered by `name`.
- MUST: `remove` MUST delete the schedule and return `NotFound` for an unknown id.
- MUST: `set_enabled` MUST set `enabled` and return `NotFound` for an unknown id.
- Accept: after `set_enabled(id, false)`, `list` shows `enabled = false`.

**REQ-CRON-0105: run invokes each enabled schedule when due, skipping overlaps.**
- MUST: `run` MUST invoke an enabled schedule at each time its expression makes it due.
- MUST: `run` MUST skip a due time while the same schedule's previous run is still in progress.
- MUST NOT: `run` MUST NOT invoke a disabled schedule.
- Accept: with a manual clock advanced 3 minutes, `0 * * * * *` runs 3 times; with a run held open by the test, the next due time is skipped; a disabled schedule runs 0 times.

**REQ-CRON-0106: A schedule that missed due times runs once.**
- MUST: when `run` starts, or the clock jumps forward, and a schedule missed one or more due times, `run` MUST invoke it once, not once per missed time.
- Accept: a manual clock jumped 10 minutes yields 1 run of a `0 * * * * *` schedule.

**REQ-CRON-0107: trigger runs a schedule now.**
- MUST: `trigger` MUST invoke the schedule's job, pass the result to `CronApp::on_result`, update `last_run_at` and `last_error`, and return the result.
- MUST NOT: `trigger` MUST NOT change the schedule's next due time.
- Accept: `trigger` on an `echo {}` job returns `[{}]` and sets `last_run_at`.

**REQ-CRON-0108: Each run's result goes to the app.**
- MUST: after each run, sc-cron MUST call `CronApp::on_result` with the run's `Result<Output, InvokeError>`.
- MUST: after each run, sc-cron MUST write `last_run_at` and `last_error` (none on success) to the schedule row.
- MUST NOT: sc-cron MUST NOT store hook output lines.
- Accept: a failing job leaves `last_error.kind = Exited` and the app receives the same error.

**REQ-CRON-0109: Each run gets the environment the app builds.**
- MUST: before each run, sc-cron MUST call `CronApp::env` for that schedule and pass the result to `invoke`.
- MUST: when `CronApp::env` fails, sc-cron MUST record the error as the run's result and not start the job.
- Accept: two schedules receive different `env` maps from a test app and their children print them.

**REQ-CRON-0110: Runs are logged unless the app turns logging down.**
- MUST: when a log receiver is supplied at `LogLevel::All`, sc-cron MUST emit one event per run with the schedule id, outcome kind and duration.
- MUST: at `LogLevel::Errors`, sc-cron MUST emit events only for failed runs; at `Off`, none.
- MUST NOT: sc-cron MUST NOT include environment values or hook output lines in log events.
- Accept: a recording receiver sees 2 events for 2 runs at `All`, 1 for one failure at `Errors`, 0 at `Off`.

**REQ-CRON-0111: Shutdown cancels and joins.**
- MUST: when `run`'s cancel token fires, `run` MUST cancel every in-progress invoke, wait for each to finish, and then return.
- Accept: with two runs held open by the test, firing the token returns only after both report `Cancelled`.

**REQ-CRON-0112: sc-cron never names Monty.**
- MUST NOT: sc-cron's dependencies MUST NOT include `monty`, `monty-types` or `monty-invoke` under any feature.
- Accept: `cargo tree -p sc-cron --all-features -e normal,build,dev` lists none of them.

### sc-storage

**REQ-STO-0101: Readers can only read.**
- MUST: `sc-storage` MUST define `Reader<T>` with `get`, `select` and `count`, and no method that changes data.
- Accept: a read-only adapter implementing only `Reader<T>` compiles and passes the shared reader conformance suite.

**REQ-STO-0102: Writers can read and change rows.**
- MUST: `Writer<T>` MUST extend `Reader<T>` and add `insert` (returning the key), `upsert`, `delete` and `delete_where`.
- Accept: the shared conformance suite inserts a row with an auto key and reads it back by the returned key.

**REQ-STO-0103: Queries cover filtering, ordering and paging.**
- MUST: `Query` MUST support the operators eq, ne, lt, le, gt, ge, in, like, is_null and is_not_null combined with AND, plus order, limit and offset.
- Accept: the conformance suite checks each operator, a two-column order and limit/offset paging against SQLite and the sqlx adapter.

**REQ-STO-0104: Groups of reads and writes can run atomically.**
- MUST: `Transactional::transaction` MUST commit every write in the closure when it returns `Ok` and none when it returns `Err`.
- MUST: the transaction handle MUST implement `Writer<T>` for every row type, including `delete`.
- MUST: an adapter MUST rerun the closure when the transaction ends in a write conflict.
- Accept: a closure that inserts two rows then returns `Err` leaves neither row.

**REQ-STO-0105: Sync and async are separate features with the same traits.**
- MUST: the `async` feature MUST expose the traits with `async fn`, and the `sync` feature the same traits without `async`.
- MUST: feature-specific code MUST live in `src/async/` and `src/sync/`.
- Accept: the crate builds with `--no-default-features --features sync`, with `--features async`, and with both.

**REQ-STO-0106: Public storage items name their record.**
- MUST: every public trait, struct and method in sc-storage MUST carry a `#[sc_lint(record("<ID>"))]` attribute naming the record that requires it.
- Accept: sc-lint reports zero public sc-storage items without a record attribute. Depends on sc-lint adding the `record` directive.

**REQ-DBSQ-0101: Raw SQL is available on SQLite.**
- MUST: `sc-runtime-db-sqlite` MUST provide `SqlReader::query` and `SqlWriter::execute` taking SQL text and positional parameters.
- MUST NOT: these methods MUST NOT interpolate parameters into the SQL text.
- Accept: a JOIN with a `?` parameter returns the expected rows; a parameter containing `'; DROP TABLE x; --` is stored as text.

### Non-functional

**NFR-RUN-0101: Performance meets or exceeds atm-core.**
- MUST: the SQLite write benchmark MUST reach at least 46,000 writes/s with zero errors, and at least atm-core's median on the same host, on the release source.
- MUST: the hook benchmark MUST run the same hook as a monty-invoke job, a Python job and a bash job through sc-cron, and publish the median and p99 call latency of each in `site/reports/`.
- Accept: the campaign reports in `site/reports/` show both comparisons at the release tag.

**NFR-RUN-0102: Each crate stays within its approved size.**
- MUST: CI MUST fail when a crate's sc-lint production-line count exceeds its budget in section 7.
- MUST NOT: a change to a budget or a line-count exclusion MUST NOT merge in the same pull request as the code it measures.
- Accept: a pull request one line over budget fails; one at exactly the budget passes.

### Decisions

**ADR-RUN-0025: Invocation is a general crate; cron is a thin consumer.**
- Context: sc-cron and sc-cron-commands total 11,490 lines; process, Python and Monty each carry their own run, failure and environment handling, and Monty is wired into cron as a hook.
- Options: (a) keep sc-cron and simplify inside; (b) split with adapters keeping 0.5 wire compatibility; (c) general sc-invoke + monty-invoke, thin sc-cron, no 0.5 compatibility.
- Decision: (c). No 0.5 consumer needs compatibility, and task hooks need invocation without cron. Amends the sc-cron rows of ADR-RUN-0024; supersedes ADR-RUN-0016, ADR-RUN-0018 and ADR-RUN-0019.
- Consequences: the generated daemon migrates; existing 0.5 cron rows are not migrated.

**ADR-RUN-0026: One Reader/Writer storage contract for rusqlite and sqlx.**
- Context: sc-storage has five async traits and five blocking twins; the transaction handle cannot delete, and insert returns no key.
- Decision: `Reader`, `Writer: Reader` and `Transactional` in `async/` and `sync/`; richer queries via extension traits or raw SQL. Amends ADR-RUN-0023 and the sc-storage rows of ADR-RUN-0024.
- Consequences: atm-core and beads-cache adapt their calls when they migrate.

## 6. Existing records

| Record | Action | Becomes |
| --- | --- | --- |
| REQ-CRON-0001 cron layered on sc-runtime | Keep | |
| REQ-CRON-0002 crontab strings | Retire | REQ-CRON-0102 |
| REQ-CRON-0003 Rust, Python or Monty hook | Retire | REQ-INV-0001..0008, REQ-MINV-0001..0004 |
| REQ-CRON-0004 schedule table created by the app | Retire | REQ-CRON-0101 |
| REQ-CRON-0005 one error enum | Keep | |
| REQ-CRON-0019 explicit hook environment | Retire | REQ-INV-0004, REQ-CRON-0109 |
| REQ-CRON-0020 store on the storage traits, sync and async | Retire | REQ-CRON-0101, REQ-STO-0105 |
| REQ-CRON-0021 bounded schedule queries | Retire | REQ-STO-0103 (limit/offset) |
| NFR-CRON-0001 no database client | Retire | REQ-CRON-0101 |
| NFR-CRON-0002 env isolation and redaction | Retire | REQ-INV-0004 (isolation), REQ-CRON-0110 (no env in logs) |
| REQ-CRNC-0001, REQ-CRNC-0002, NFR-CRNC-0001 (sc-cron-commands) | Retire | the crate is removed; commands are sc-cron methods |
| REQ-STO-0001, 0003, 0005, 0012 | Retire | REQ-STO-0101..0105 (0003's conflict rerun moves into 0104) |
| REQ-STO-0002 (row describes its table), 0004 (errors, `retryable()`), 0006 (conformance suite) | Keep | |
| PRD-CRON-1..6 | Keep | PRD-CRON-2 now reads `Writer<CronRow>`; PRD-CRON-6 is the `input` JSON |
| PRD-MONTY-2, -3 | Amend | monty-invoke depends on Monty; JSON at the invoke edge |
| PRD-MONTY-5 | Amend | compiled form cached in memory by SHA-256 (REQ-MINV-0002), no table |
| ADR-RUN-0013 sc-cron is the SQLite cron crate | Amend | storage-generic through `Writer` |
| ADR-RUN-0014 optional schedule row limit | Retire | not needed by any caller |
| ADR-RUN-0016, ADR-RUN-0018, ADR-RUN-0019 | Retire | ADR-RUN-0025 |
| ADR-RUN-0023 one storage contract | Amend | ADR-RUN-0026 |
| ADR-RUN-0024 public API | Amend | new crate rows (sc-invoke, monty-invoke) and storage rows; note added when ADR-RUN-0024 lands (draft on `records/adr-run-0024-api-develop`) |

## 7. Size and footprint

The reduction comes from removing duplicated and unneeded machinery. The SQLite writer is an atm-core copy kept for performance and is not part of the reduction. Budgets are estimates until a size sketch confirms them; Rand freezes them after the sketch.

| Crate | Today | Budget | Main reduction |
| --- | --- | --- | --- |
| sc-cron | 10,779 | 900 | hook protocol, env policy, reconciliation, failure taxonomy, consumer-contract scopes, duplicate stores, jitter removed |
| sc-cron-commands | 711 | 0 | crate removed |
| sc-invoke | 0 | 600 | reuses today's process supervisor (396 lines) |
| monty-invoke | 0 | 700 | one Monty path replaces three files (1,126 lines) |
| sc-storage | 682 | 550 | 10 traits become 3 per mode |
| sc-runtime-db-sqlite | 3,922 | 3,922 + 150 | copy unchanged; raw-SQL extension added |
| **Cron, invoke, Monty** | **11,490** | **2,200** | **−9,290 (−81%)** |
| **Storage traits** | **682** | **550** | **−132** |

What was simplified in this revision: the cron stop check is gone (hooks emit lines; the app acts), one `CronApp` trait replaces separate env, output and admission seams, overlap has one rule, jitter and the compiled-script table are dropped, command admission is deferred, and the storage traits shrink from ten to three per mode.

## 8. Open items

1. **sc-lint `record` directive.** `sc-lint-attributes` 0.8.9 has only boundary directives. REQ-STO-0106 needs a `record("<ID>")` directive added in sc-lint first. Who takes it?
2. **Hook benchmark threshold.** NFR-RUN-0101 now compares monty-invoke with Python and bash (Rand, 6 Dec). Is there a pass threshold (for example monty-invoke median below Python's), or is it report-only?
