# PRD: split sc-cron into sc-invoke, monty-invoke and sc-cron

2026-12-06 · Rand Lee · Status: Draft, pending Rand's approval

## Problem and goal

sc-cron plus sc-cron-commands is 11,490 production lines (sc-lint at f7712de: 10,779 + 711) for a feature whose optimal size is about 1,800 across three crates. The bulk is specific machinery stacked on one simple job: store a cron string, run a process, Python or Monty job when it is due, and record the outcome.

The goal is three small crates with general boundaries:

- **sc-invoke** runs a job (process or Python) and returns an exit status and message. Any caller can use it.
- **monty-invoke** runs a Monty script through the same interface. Any caller can use it, cron included.
- **sc-cron** stores schedules, runs them when due through whichever invokers the application registers, and exposes add, list, remove and trigger.

The size limit here is the expected optimal size of the design, not a growth cap. An implementation that exceeds it is treated as a design defect and redesigned toward the general solution.

## Scope and non-goals

The split keeps every capability Rand asked for and removes the machinery built around it.

**In scope:**

- Schedules stored as a cron string plus a job, one row each.
- Job kinds: process, Python (a process preset) and Monty.
- Per-job environment and working directory, as part of process execution.
- Timeout and cancel for every job, from `tokio::time::timeout` and `tokio_util::sync::CancellationToken`.
- Process-group kill on timeout or cancel, so no child outlives its job.
- Commands: add, list, remove, trigger.
- Outcome recorded as exit status plus error message, and the last run time.
- Async API by default; a blocking facade behind a `blocking` feature.

**Non-goals (removed):**

- The Python hook protocol (`cron.stop` / `cron.tick`, JSON on stdin).
- Environment policy beyond a job's `env` map (dotenv files, resolved references, daemon-env passthrough rules).
- Worker write reconciliation and slot-generation tracking.
- The consumer-contract cancellation scopes.
- The typed failure taxonomy and legacy failure-text decoder.
- A second, separate blocking store implementation.
- sc-cron-commands: versioned wire DTOs, swappable executor port and target authorization.
- Run history beyond the last run (open decision 3).

## Crate layout

Arrows point to dependencies.

```
                 Application (daemon)
          registers invokers, runs Cron
          /            |               \
         v             | registers      v
     sc-cron           |            monty-invoke
  table, loop,         |          MontyInvoker (kind monty)
  add/list/remove/     |                |         \
  trigger              |                |          v
   |      |      \     v                v        monty
   v      v       -> sc-invoke <--------+     (interpreter)
sc-command sc-storage   Invoker trait + registry
CLI + MCP  AtomicStorage  process, Python
```

sc-cron and monty-invoke have no edge between them. The application registers a ProcessInvoker and, when it includes Monty, a MontyInvoker; sc-cron runs every job through whatever is registered.

## Public interfaces

These are the only public items in the three crates; everything else is private. They replace the sc-cron and sc-cron-commands rows of ADR-RUN-0024, so the snapshot gate needs Rand's approval for this change.

### sc-invoke

```rust
/// Extensible job kind: "process", "python", "monty", or an application's own.
pub struct JobKind(/* private String */);
impl JobKind { pub fn new(name: &str) -> Result<Self, InvokeError>; pub fn as_str(&self) -> &str; }

/// One job: its kind, the kind-specific spec, and a time limit.
pub struct Job { pub kind: JobKind, pub spec: serde_json::Value, pub timeout: std::time::Duration }

/// A finished run. exit_code 0 = success; message = result or error text, capped.
pub struct Outcome { pub exit_code: i32, pub message: String }

/// Why a job did not finish.
pub enum InvokeError { InvalidSpec(String), UnknownKind(JobKind), SpawnFailed(String), TimedOut, Cancelled }

/// Runs one kind of job. Object-safe (async-trait) so a registry can hold several.
#[async_trait::async_trait]
pub trait Invoker: Send + Sync {
    fn kind(&self) -> JobKind;
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError>;
    async fn invoke(&self, job: &Job, cancel: tokio_util::sync::CancellationToken)
        -> Result<Outcome, InvokeError>;
}

/// Invokers keyed by kind, filled by the application at startup.
pub struct Invokers { /* private */ }
impl Invokers {
    pub fn new() -> Self;
    pub fn register(&mut self, invoker: Box<dyn Invoker>) -> Result<(), InvokeError>;
    pub fn get(&self, kind: &JobKind) -> Option<&dyn Invoker>;
}

/// Process jobs: spec = { argv: [String], cwd: Option<String>, env: {String: String} }.
pub struct ProcessInvoker;
/// Python jobs: spec = { script, args, cwd, env }; runs python3 through ProcessInvoker.
pub struct PythonInvoker;
```

### monty-invoke

```rust
/// Monty jobs: spec = { source: String, inputs: serde_json::Value }.
/// Success: exit_code 0, message = the script's result as JSON. Error: exit_code 1, message = the error.
pub struct MontyInvoker { /* private: limits */ }
impl MontyInvoker { pub fn new(limits: MontyLimits) -> Self; }
impl sc_invoke::Invoker for MontyInvoker { /* kind = "monty" */ }
pub use monty::MontyLimits; // the interpreter's own limits type, not a wrapper
```

### sc-cron

```rust
/// A parsed five-field crontab string.
pub struct CronExpr(/* private */);
impl CronExpr { pub fn parse(s: &str) -> Result<Self, CronError>; pub fn as_str(&self) -> &str; }

pub struct ScheduleId(/* private */);

/// One stored schedule; implements sc_storage::StorageRow.
pub struct Schedule {
    pub id: ScheduleId, pub name: String, pub cron: CronExpr, pub job: sc_invoke::Job,
    pub enabled: bool, pub last_run_at: Option<Timestamp>, pub last_outcome: Option<sc_invoke::Outcome>,
}

pub struct NewSchedule { pub name: String, pub cron: String, pub job: sc_invoke::Job }

pub enum CronError { InvalidCron(String), Invoke(sc_invoke::InvokeError), NotFound(ScheduleId), Storage(sc_storage::StorageError) }

/// The scheduler: storage + the application's invokers.
pub struct Cron<S> { /* private */ }
impl<S: sc_storage::AtomicStorage> Cron<S> {
    pub fn new(storage: S, invokers: std::sync::Arc<sc_invoke::Invokers>) -> Self;
    pub async fn add(&self, new: NewSchedule) -> Result<ScheduleId, CronError>;
    pub async fn list(&self) -> Result<Vec<Schedule>, CronError>;
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), CronError>;
    pub async fn trigger(&self, id: &ScheduleId) -> Result<sc_invoke::Outcome, CronError>;
    /// Runs due schedules until cancel fires.
    pub async fn run(&self, cancel: tokio_util::sync::CancellationToken) -> Result<(), CronError>;
}

#[cfg(feature = "blocking")]
/// Blocking facade: the same five methods, delegating to Cron.
pub struct BlockingCron<S> { /* private */ }
```

`Timestamp` is sc-cron's existing type (wraps `chrono::DateTime<Utc>`). `async-trait` and `cron` are existing dependencies; `tokio-util` (for `CancellationToken`) is the only new one.

## Commands

Four commands, each defined once in sc-cron and projected to the CLI and MCP by sc-command (`Envelope<T>`, `OpError`, `IntoMcp`). There is no separate commands crate and no versioned DTO layer.

| Command | Input | Returns | Errors |
| --- | --- | --- | --- |
| add | name, cron string, job (kind, spec, timeout) | schedule id | invalid cron; unknown job kind; invalid spec |
| list | none | all schedules, ordered by name | storage |
| remove | schedule id | nothing | not found |
| trigger | schedule id | outcome (exit code, message) | not found; invoke error |

`trigger` runs the job immediately and records its outcome like a scheduled run. It does not change the schedule's next due time.

## Records

The records below use the repo's REQ format (MUST / MUST NOT, rationale, acceptance criteria), one obligation per statement, so judge-jev can score them. All are Proposed, version 0.1.0, created 2026-12-06. The sc-cron records supersede the current REQ-CRON-0001 onward.

### sc-invoke

#### REQ-INV-0001: One object-safe Invoker trait runs every job kind

**MUST statements:**

- `sc-invoke` MUST define the `Invoker` trait with the methods `kind`, `validate` and `invoke`.
- `Box<dyn Invoker>` MUST compile, so one registry can hold invokers of different kinds.

**Rationale:** Cron, the CLI and other callers run jobs through one interface instead of one pipeline per kind.

**Acceptance criteria:**

- [ ] A test stores a `ProcessInvoker` and a test invoker in one `Invokers` and calls each through `&dyn Invoker`.

#### REQ-INV-0002: The registry rejects a duplicate kind

**MUST statements:**

- `Invokers::register` MUST return an error when an invoker of the same `JobKind` is already registered.
- `Invokers::get` MUST return `None` for a kind that was never registered.

**Rationale:** One kind maps to one invoker, so a job's behaviour never depends on registration order.

**Acceptance criteria:**

- [ ] Registering two invokers of kind `process` returns an error on the second call.
- [ ] `get` for kind `missing` returns `None`.

#### REQ-INV-0003: A process job runs its argv without a shell

**MUST statements:**

- `ProcessInvoker` MUST start `argv[0]` with `argv[1..]` as its arguments.
- `ProcessInvoker` MUST set the child's working directory to the spec's `cwd` when it is present.
- `ProcessInvoker` MUST set each variable in the spec's `env` map in the child's environment.

**MUST NOT statements:**

- `ProcessInvoker` MUST NOT run the command through a shell.

**Rationale:** Environment handling belongs to process execution, and argv without a shell avoids quoting and injection bugs.

**Acceptance criteria:**

- [ ] A job with argv `["printenv", "X"]` and env `{X: "1"}` returns exit code 0 and message `1`.
- [ ] A job whose argument is `$(echo hi)` receives that literal string.

#### REQ-INV-0004: A stopped job leaves no child process running

**MUST statements:**

- When a job's timeout elapses, `ProcessInvoker` MUST kill the job's whole process group on Unix and its job object on Windows.
- When the cancel token fires, `ProcessInvoker` MUST kill the job's whole process group on Unix and its job object on Windows.
- `invoke` MUST return only after the child has been reaped.

**Rationale:** A job that forks a worker must not outlive its time limit.

**Acceptance criteria:**

- [ ] A script that starts a background `sleep 60` and exits leaves no `sleep` process after a 1-second timeout.

#### REQ-INV-0005: Timeout and cancel return typed errors

**MUST statements:**

- `invoke` MUST return `InvokeError::TimedOut` when the job's `timeout` elapses before the job finishes.
- `invoke` MUST return `InvokeError::Cancelled` when the cancel token fires before the job finishes.
- `sc-invoke` MUST implement timeout with `tokio::time::timeout` and cancel with `tokio_util::sync::CancellationToken`.

**Rationale:** Imported crates already provide general timeout and cancel; no local scope framework is needed.

**Acceptance criteria:**

- [ ] A `sleep 5` job with a 100 ms timeout returns `TimedOut`, tested with tokio's paused clock.
- [ ] Cancelling the token during a `sleep 5` job returns `Cancelled`.

#### REQ-INV-0006: A finished run is an exit code and a message

**MUST statements:**

- `invoke` MUST return `Outcome { exit_code, message }` for every job that ran to completion.
- For a process job, `exit_code` MUST be the child's exit code and `message` MUST be its stderr, or its stdout when stderr is empty.
- `message` MUST be truncated to at most `MAX_MESSAGE_BYTES` (4,096 bytes, open decision 4).

**Rationale:** Rand ruled that an error message plus an exit status is sufficient.

**Acceptance criteria:**

- [ ] `sh -c "echo bad >&2; exit 3"` returns exit code 3 and message `bad`.
- [ ] A job printing 10,000 bytes returns a message of 4,096 bytes.

#### REQ-INV-0007: Python is a preset over process execution

**MUST statements:**

- `PythonInvoker` MUST run `python3` with the spec's `script` followed by its `args`, through the same code path as `ProcessInvoker`.

**MUST NOT statements:**

- `sc-invoke` MUST NOT contain a second process supervisor for Python.

**Rationale:** Python is a process; a second runner would duplicate the supervisor.

**Acceptance criteria:**

- [ ] A Python job that exits 2 returns exit code 2.

#### REQ-INV-0008: sc-invoke has no Monty dependency

**MUST NOT statements:**

- The `Cargo.toml` of `sc-invoke` MUST NOT list `monty`, `monty-types` or `monty-invoke` as a dependency.

**Rationale:** Builds that only run processes must not link the Monty interpreter.

**Acceptance criteria:**

- [ ] `cargo tree -p sc-invoke` shows no crate named `monty`.

### monty-invoke

#### REQ-MINV-0001: MontyInvoker runs Monty jobs through the Invoker trait

**MUST statements:**

- `monty-invoke` MUST provide `MontyInvoker`, which implements `sc_invoke::Invoker` with kind `monty`.
- `MontyInvoker::invoke` MUST run the spec's `source` with the spec's `inputs` bound as the script's inputs.

**Rationale:** Monty is a general capability any caller can use, not a cron hook.

**Acceptance criteria:**

- [ ] A Monty job whose source returns `inputs["a"] + 1` with inputs `{a: 1}` returns exit code 0 and message `2`.

#### REQ-MINV-0002: A Monty result maps to an exit code and a message

**MUST statements:**

- When the script returns, `MontyInvoker` MUST return exit code 0 and the result serialized as JSON in `message`.
- When the script raises an error, `MontyInvoker` MUST return exit code 1 and the error text in `message`.

**Rationale:** Every job kind reports the same `Outcome`, so cron records all kinds the same way.

**Acceptance criteria:**

- [ ] A script that raises `ValueError("x")` returns exit code 1 and a message containing `x`.

#### REQ-MINV-0003: Monty jobs honour timeout and cancel

**MUST statements:**

- `MontyInvoker` MUST return `InvokeError::TimedOut` when the job's `timeout` elapses before the script finishes.
- `MontyInvoker` MUST return `InvokeError::Cancelled` when the cancel token fires before the script finishes.

**Rationale:** A long-running script must stop like any other job.

**Acceptance criteria:**

- [ ] A script with an infinite loop and a 100 ms timeout returns `TimedOut`.

#### REQ-MINV-0004: monty-invoke does not depend on sc-cron

**MUST NOT statements:**

- The `Cargo.toml` of `monty-invoke` MUST NOT list `sc-cron` as a dependency.

**Rationale:** Monty and cron are siblings; the application connects them at startup.

**Acceptance criteria:**

- [ ] `cargo tree -p monty-invoke` shows no crate named `sc-cron`.

### sc-cron

#### REQ-CRON-0101: A schedule is one row with a cron string and a job

**MUST statements:**

- Each schedule MUST be stored as one `Schedule` row holding `id`, `name`, `cron`, `job`, `enabled`, `last_run_at` and `last_outcome`.
- `Schedule` MUST implement `sc_storage::StorageRow`.

**Rationale:** One table holds everything cron needs.

**Acceptance criteria:**

- [ ] A schedule written with `add` and read back with `list` has the same field values.

#### REQ-CRON-0102: add rejects an invalid cron string

**MUST statements:**

- `add` MUST accept a standard five-field crontab string (minute, hour, day of month, month, day of week).
- `add` MUST return `CronError::InvalidCron` for any string that is not a valid five-field crontab.

**Rationale:** A bad schedule fails when it is added, not when it is due.

**Acceptance criteria:**

- [ ] `add` with `*/5 * * * *` succeeds.
- [ ] `add` with `61 * * * *` returns `InvalidCron`.

#### REQ-CRON-0103: add rejects a job no registered invoker can run

**MUST statements:**

- `add` MUST return `CronError::Invoke(InvokeError::UnknownKind)` when no invoker is registered for the job's kind.
- `add` MUST call the registered invoker's `validate` on the job's spec and return its error when it fails.

**Rationale:** A build without Monty refuses Monty jobs up front instead of failing at run time.

**Acceptance criteria:**

- [ ] With only `ProcessInvoker` registered, `add` of a `monty` job returns `UnknownKind`.
- [ ] `add` of a `process` job with an empty `argv` returns `InvalidSpec`.

#### REQ-CRON-0104: list returns every schedule

**MUST statements:**

- `list` MUST return every stored schedule, ordered by `name`.

**Rationale:** Operators see all schedules in a stable order.

**Acceptance criteria:**

- [ ] After adding schedules `b` and `a`, `list` returns `a` then `b`.

#### REQ-CRON-0105: remove deletes one schedule

**MUST statements:**

- `remove` MUST delete the schedule with the given id.
- `remove` MUST return `CronError::NotFound` when no schedule has that id.

**Rationale:** Removing a missing schedule is reported, never silently ignored.

**Acceptance criteria:**

- [ ] After `remove`, `list` no longer contains the schedule.
- [ ] A second `remove` of the same id returns `NotFound`.

#### REQ-CRON-0106: trigger runs a schedule's job now

**MUST statements:**

- `trigger` MUST run the schedule's job through its registered invoker and return the `Outcome`.
- `trigger` MUST record the run's `last_run_at` and `last_outcome` the same way a scheduled run does.

**MUST NOT statements:**

- `trigger` MUST NOT change when the schedule is next due.

**Rationale:** Operators can run a job on demand without editing its schedule.

**Acceptance criteria:**

- [ ] `trigger` on an `echo ok` job returns exit code 0 and sets `last_run_at`.

#### REQ-CRON-0107: run executes each due schedule once per due time

**MUST statements:**

- `run` MUST invoke each enabled schedule once for each time its cron string makes it due.
- `run` MUST skip a due time while the same schedule's previous run is still in progress (open decision 2).
- `run` MUST return when its cancel token fires, after cancelling the runs in progress.

**MUST NOT statements:**

- `run` MUST NOT invoke a schedule whose `enabled` is false.

**Rationale:** The loop is the only scheduling logic; overlap is resolved by one simple rule.

**Acceptance criteria:**

- [ ] With a test clock (open decision 5), a `* * * * *` schedule runs 3 times in 3 simulated minutes.
- [ ] A disabled schedule runs 0 times in 3 simulated minutes.

#### REQ-CRON-0108: A run's result is written in one storage write

**MUST statements:**

- After each run, sc-cron MUST write `last_run_at` and `last_outcome` in a single `AtomicStorage` transaction.

**MUST NOT statements:**

- sc-cron MUST NOT re-read a schedule to reconcile an uncertain write.

**Rationale:** One transaction makes the write atomic, so no reconciliation machinery is needed.

**Acceptance criteria:**

- [ ] A storage failure during the result write returns `CronError::Storage` and leaves the previous `last_run_at` unchanged.

#### REQ-CRON-0109: sc-cron depends only on general crates

**MUST statements:**

- The `Cargo.toml` of `sc-cron` MUST list `sc-invoke`, `sc-storage` and `sc-command` as its only workspace dependencies.

**MUST NOT statements:**

- The `Cargo.toml` of `sc-cron` MUST NOT list `monty`, `monty-types` or `monty-invoke` as a dependency.

**Rationale:** Cron uses whatever invokers the application registers and never names Monty.

**Acceptance criteria:**

- [ ] `cargo tree -p sc-cron` shows no crate named `monty`.

#### REQ-CRON-0110: The blocking API is a facade behind a feature

**MUST statements:**

- `BlockingCron` MUST exist only when the `blocking` feature is enabled.
- Each `BlockingCron` method MUST call the matching `Cron` method.

**MUST NOT statements:**

- sc-cron MUST NOT contain a second schedule-store implementation for blocking callers.

**Rationale:** Sync and async share one implementation; the flag only adds the facade.

**Acceptance criteria:**

- [ ] `cargo build -p sc-cron --no-default-features --features async` compiles without `BlockingCron`.

#### REQ-CRON-0111: The four commands are defined once for CLI and MCP

**MUST statements:**

- sc-cron MUST expose `add`, `list`, `remove` and `trigger` through sc-command so that each is available as a CLI command and as an MCP tool.

**MUST NOT statements:**

- The workspace MUST NOT contain a `sc-cron-commands` crate.

**Rationale:** sc-command already projects one definition to both front ends.

**Acceptance criteria:**

- [ ] The CLI and the MCP tool list both show the four commands.

### Non-functional

#### NFR-CRON-0001: Each crate stays within its approved size

**MUST statements:**

- CI MUST fail when the sc-lint production-line count of `sc-invoke`, `monty-invoke` or `sc-cron` exceeds its budget in the Size budgets section.

**MUST NOT statements:**

- A change to a budget or a line-count exclusion MUST NOT merge in the same pull request as the code it measures.

**Rationale:** The budget is the expected optimal size; exceeding it signals a design defect.

**Acceptance criteria:**

- [ ] A pull request that adds 50 lines over a crate's budget fails CI.

### Decision

#### ADR-RUN-0025: Split sc-cron into sc-invoke, monty-invoke and sc-cron

**Context:** sc-cron and sc-cron-commands total 11,490 production lines. Process, Python and Monty each carry their own run, failure and environment handling, and Monty is wired into cron as a hook.

**Decision:** Running a job moves to the general `sc-invoke` (process, Python) and `monty-invoke` (Monty) behind one `Invoker` trait. sc-cron keeps only the schedule table, the due-time loop and four commands, and runs jobs through invokers the application registers. This amends the sc-cron and sc-cron-commands rows of ADR-RUN-0024.

**Consequences:** Any caller can run jobs without cron. Builds without Monty do not link the interpreter. The hook protocol, environment policy, reconciliation, failure taxonomy, consumer-contract scopes and sc-cron-commands are removed.

## Size budgets

Proposed budgets total 1,800 production lines, against 11,490 today. They are arch-ai's estimate of the optimal size; Rand sets the final numbers when he approves this PRD.

| Crate | Today (sc-lint prod) | Proposed budget | What it holds |
| --- | --- | --- | --- |
| sc-invoke | 0 (new) | 600 | Invoker trait, registry, process supervisor, Python preset |
| monty-invoke | 0 (new) | 400 | MontyInvoker over the Monty interpreter |
| sc-cron | 10,779 | 800 | table, loop, four commands, blocking facade |
| sc-cron-commands | 711 | 0 (removed) | — |
| **Total** | **11,490** | **1,800** | |

The today column is sc-lint at f7712de. Tests and constants are excluded from both columns, per the counting rule.

## Removal map

Every area of today's sc-cron either moves to a new crate, shrinks into the thin sc-cron, or is removed. Line counts are rough per-file counts that include inline tests; sc-lint's production numbers are lower.

| Today | Files | ~Lines | Becomes |
| --- | --- | --- | --- |
| Process supervisor | `process.rs` | 990 | moves to sc-invoke `ProcessInvoker` |
| Monty integration | `monty_run.rs`, `monty_host.rs`, `monty_compose.rs`, `worker/worker_runs.rs` Monty feed | 1,570+ | rewritten as monty-invoke `MontyInvoker` |
| Python hook protocol | `hook.rs` | 760 | removed; Python runs once via `PythonInvoker` |
| Environment policy | `environment.rs`, `environment/resolve.rs` | 740 | removed; a job's `env` map in sc-invoke |
| Failure taxonomy | `run_failure.rs` | 300 | removed; `Outcome { exit_code, message }` |
| Consumer-contract scopes | `consumer_contract.rs` | 330 | removed; tokio timeout + `CancellationToken` |
| Worker reconciliation and slots | `worker.rs`, `worker/worker_runs.rs` | 1,600 | removed; one transaction per result |
| Blocking store | `blocking/cron_storage.rs` | 450 | removed; `BlockingCron` facade |
| Async store | `storage/adapter.rs`, `storage/create.rs` | 950 | shrinks into sc-cron's table access |
| Scheduler and due runs | `scheduler.rs`, `scheduler/run_due.rs` | 2,130 | shrinks into `Cron::run` |
| Errors, operations, types | `error.rs`, `operation.rs`, `types.rs` | 1,480 | shrinks into `CronError`, `Schedule`, `NewSchedule` |
| Clock abstraction | `clock.rs` | 280 | open decision 5: cron due times use wall-clock time, which tokio's paused clock does not move |
| sc-cron-commands | whole crate | 711 | removed; commands via sc-command |

The Monty host adapters `sc_compose_run` and `atm_run` (REQ-CRON-0003 today) are not carried over; open decision 1 asks whether they stay.

## Open decisions

Rand's calls, in the order they block the work:

1. **Monty host functions.** Keep `sc_compose_run` and `atm_run` as functions a Monty script can call, as a registry option on `MontyInvoker`, or drop them?
2. **Overlap rule.** When a schedule comes due while its previous run is still going: skip that due time (proposed), or queue it?
3. **History.** Last run only (proposed), or a run-history table?
4. **Message cap.** `MAX_MESSAGE_BYTES` = 4,096 (proposed), or another size?
5. **Clock.** Cron due times follow wall-clock time. Keep a one-method `Clock` trait so tests can move time, or test the loop with real time at second resolution?
6. **Names.** `monty-invoke` or `sc-monty-invoke`? Every other crate carries `sc-`.
7. **Budgets.** Approve 600 / 400 / 800, or set others.
8. **API approval.** This replaces the sc-cron rows of ADR-RUN-0024, so the public-surface snapshot changes; it needs Rand's approval as ADR-RUN-0025.
