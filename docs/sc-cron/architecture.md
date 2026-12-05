# sc-cron Architecture

**Status:** Active as of 2026-10-28. Binding decisions: [ADR-RUN-0013](../architecture.md) and [ADR-RUN-0016](../architecture.md). Sprints `b-3` through `b-17` establish the contract below.

Port source: beads-cache `integrate/phase-b` commit `d5fbed94f6c3b7fa9e5a562787964a5e6f298423`.

## What this crate is

**2026-10-31 planned initial-release amendment:** [ADR-RUN-0017](../architecture.md#adr-run-0017-initial-release-observability-shim)
permits exactly cron -> command 0.1.1 with defaults off/no features for the
neutral canonical port. Published types 1.5.0 supply values. No server/runtime
link is allowed, and capability-proven upstream cleanup leaves `sc-storage` as the only sibling dependency (PRD-CRON-2).

An optional general-purpose scheduler for application-defined jobs. The consumer adds one table to its database. A row is a cron string plus a hook. The crate fires that hook. A richer start/stop API is something the consumer may build on top.

## Schedule strings

A normal string has five fields, minute first, in UTC: `minute hour day-of-month month day-of-week`. Example: `*/5 * * * *`.

`@yearly`, `@monthly`, `@weekly`, `@daily`, and `@hourly` are valid.

A six-field string is seconds first: `second minute hour day-of-month month day-of-week`. Example: `0 */5 * * * *`. A five-field string is never read as seconds.

## Configuration table

One table, created by the consumer from the CREATE TABLE text the crate ships. Columns cover the schedule name, the cron string, the timeout, a JSON payload, and the hook target. The rest of the database belongs to the consumer. The crate holds no connection; it reaches the table through `Storage<CronRow>` and `AtomicStorage`.

The first published schema is `SCHEMA_VERSION = 1`. Its table contains the
required usable columns, defaults, constraints, and indexes, including
canonical `hook_environment` JSON with empty default
`{"dotenv":[],"variables":{}}`. The consumer runs the version 1 CREATE TABLE text; the crate executes no schema statement. The scheduler's initial load is the validation: a table whose columns that read cannot decode is rejected with recreate guidance (busy, unavailable or timeout errors are reported as what they are), and because the load only reads, nothing is modified. `SCHEMA_VERSION` names the shipped text and is not compared with the database. There is no migration ladder or backwards-compatibility promise
for unreleased development files. An incompatible development table is
rejected with recreate guidance without modifying it; future compatibility
starts with the released schema.

The number of schedule rows is not capped unless the embedder passes [`ScheduleLimits`](../../crates/sc-cron/src/limits.rs) ([ADR-RUN-0014](../architecture.md)). `max_schedule_rows: None` is the library default and means unlimited. The count is every row that has not ended, enabled and disabled together. Replacing a name that is already counted does not change the count. Ending a row (`Scheduler::stop`, including a stop-check delete) frees a slot in that same store transaction. A new name over the limit is `CronError::InvalidSpec`; the detail names the limit and the current count. There is no new `CronError` variant. Lowering the limit does not delete rows. Each row's name, expression, timeout, module path, source, and payload are capped in the crate. sc-cron does not depend on sc-config. The ceiling is the `ScheduleLimits` that process passed when it opened the store. It is not written into the schedule table. Every writer on one schedule table must open with identical `ScheduleLimits`. A writer opened with a different ceiling, including unlimited, does not enforce another writer's cap.

Generated applications ship sc-config key `cron.max_schedule_rows` (integer or JSON null, default `10` when the key is absent, `0` or `null` means unlimited) in `template/config/default.json`. [`template/config/cron.schema.json`](../../template/config/cron.schema.json) checks that object and allows every other key in the file, so the real default document validates. cargo-generate `exclude` copies a file without Liquid rendering and does not omit it. The cron schema is on `[template] ignore`, so a generated project does not contain it and does not contain `answers.schema.json`. The daemon reads the key into `cron::CronConfig` on every layout. No layout opens `Scheduler` yet. The layout that does maps the value and opens the scheduler:

```rust
let limits = sc_cron::ScheduleLimits::with_max_schedule_rows(
    config.cron.row_limit(),
);
let scheduler = sc_cron::Scheduler::open(storage, limits, clock, jitter)?
    .with_monty_hosts(host_registry);
```

`host_registry` is an application-built `MontyHostRegistry`. Its default is empty; the application opts into CLI adapters or registers custom handlers. sc-cron receives typed configuration and never opens the application's configuration file. See the host contract below for executable and working-directory policy.

`CronConfig::row_limit` maps JSON `null` and `0` to `None` and any positive value to `Some(NonZeroUsize)`. A missing key stays the default `10`. That mapping stays in the generated daemon. An embedder that does not use it builds `ScheduleLimits` itself. sc-cron receives `ScheduleLimits` only and does not read sc-config.

## Hook

```rust
#[non_exhaustive]
pub enum HookTarget {
    Rust,
    Python { module: std::path::PathBuf },
    Monty { source: String },
}

pub struct ScheduleSpec {
    pub name: String,
    pub expr: String,
    pub timeout: std::time::Duration,
    pub payload: serde_json::Value,
    pub hook: HookTarget,
    pub environment: HookEnvironment,
}
```

`Rust` calls the consumer's `Job` in process. `Python` runs `python3 <module> <hook-name>`. `Monty` is application-supplied source, not a cache path, and is available only with feature `monty`; it uses neither `monty-pool`, `monty-fs`, nor `monty-runtime`. Python and Monty receive a `sc-cron.hook.v1` object containing `protocol`, `event`, `schedule`, `payload`, and a microsecond UTC `deadline`; it has no beads, bd-cache, or ATM field.

### Python and Monty environment

Python and Monty rows share one `HookEnvironment`; constructors default it to
empty. Rust remains trusted in-process application code and rejects a
non-empty schedule environment rather than accepting ignored configuration.
The Rust `Job` trait does not change.

The daemon supplies `HookEnvironmentHost`, whose defaults are an empty
daemon-process allowlist, no authorized `.env` file/root, and a resolver that
resolves no references. It stores names, not captured process values. The
library never infers an invoking agent environment. One occurrence snapshot is
resolved before stop and reused for tick in this order:

1. present daemon values named in the daemon allowlist;
2. authorized absolute `.env` files in declaration order;
3. schedule `Set`, `Reference`, or `Clear` operations.

Set and a resolved reference replace an earlier value; clear removes it.
Explicit set values are canonical plaintext configuration. Values read
from the daemon, file, or resolver are not persisted. Reference requests carry
schedule name, variable name, opaque reference, and the row deadline so the
application can authorize per-schedule access. Provider errors are fieldless,
resolution is deadline-bounded, and sc-cron emits no provider prose.

Reference strings are persisted plaintext non-secret locators. Every
intermediate/final map has at most 128 entries, each stored/resolved value at
most 16 KiB, and the encoded final block at most 32,000 UTF-8 bytes. Source
oversize failures and aggregate `ENV_SNAPSHOT_LIMIT` failures are value-free.

Names, paths, values, and references are UTF-8 and NUL-free. ASCII case-fold
name collisions are rejected on every platform. An allowlisted non-Unicode
daemon value fails as `ENV_PROCESS_INVALID`. Each hook/provider-controlled
failure detail or stop reason has every distinct non-empty resolved value
replaced with `[REDACTED_ENV]`, longest first, before byte capping and before
fixed code/recovery, outcome, trace, event, or persisted-reason assembly.
Stable text, metadata, and canonical environment configuration writes are not
substituted; deliberate set values remain plaintext. This includes Python
output, Monty exception/return text, and both CLI adapters' stdout/stderr. Raw public
`HookOutput` fields remain available only to trusted direct callers; its
`Debug` omits output content. `ChildEnv`, `ChildSpec`, and `PythonHook` also
use value-free custom `Debug` so a resolved snapshot cannot leak through
supervisor configuration objects. Exact-value replacement mitigates accidental
propagation, not transformation or exfiltration by trusted hook code.

At execution, an absolute `.env` path is lexically normalized and authorized
before it is classified missing, so denied paths reveal no existence state.
An existing final regular target must equal an expected canonical file or
remain under an allowed canonical root. A missing optional target is accepted
only when its expected canonical path is covered by that policy. The bounded
UTF-8 parser accepts blanks, comments, optional `export`,
and quoted or unquoted `NAME=VALUE`; it rejects interpolation, command
substitution, duplicate names, malformed escapes, and NUL. Missing optional
files are absent; file-policy, required-file, parse, and reference failures
fail before hook source starts.

Python's child environment is cleared and populated with exactly the snapshot.
Python and both CLI adapter basenames are resolved through daemon `PATH`/Windows
`PATHEXT` before the child environment is cleared; absolute paths are retained,
and relative paths with components are made absolute against the captured
daemon current directory.
Full ambient inheritance remains available only through explicit direct-call
`ChildEnv::Inherit`. Monty resumes `Getenv` and `GetEnviron` from the same map;
missing or cleared names behave as absent. Source initialization uses a
stage-specific resume driver: top-level environment reads work, but every
registered host call, including sc_compose_run and atm_run, is denied there.
VM-local computation remains permitted. Normal
retained-module semantics apply to a value copied into a global. Every other
Monty OS call remains denied. Both CLI adapter children receive the same
snapshot and not the daemon's complete environment. Neither path mutates the
daemon process environment. Runtime lookup and enumeration preserve spelling
on Unix. Windows runtime keys are uppercased for both the Python child and
Monty `GetEnviron`, and Monty `Getenv` uses case-insensitive lookup; persisted
config retains original spelling.

The generated daemon reads its own config and constructs the typed host
policy; sc-cron never reads `sc-config`. Default generated arrays
`cron.environment.allow_process`, `allow_dotenv_files`, and
`allow_dotenv_roots` are empty. Reference
schemes such as `keychain://` remain opaque and require an embedder resolver.
The generated `cron::open` accepts the completed `HookEnvironmentHost`, so
application resolver injection is not lost during final composition.
See [ADR-RUN-0016](../architecture.md) and
[REQ-CRON-0019](requirements.md).

Monty source defines `cron_stop(hook)` and `cron_tick(hook)`. One REPL is retained per schedule name while no feed is active, so module state survives ticks. The worker always calls stop before tick; `disable` or `delete` skips tick, and an external replacement, disable, delete, or shutdown after a continuing stop check skips tick and drops the REPL. A REPL is never dropped or replaced before its feed returns. Monty feed time uses `ResourceLimits::max_feed_duration`; it is observed at interpreter checkpoints, has no memory limit, and is not aborted by worker shutdown. This is trusted in-process code: stack-overflow and allocator-abort risks are accepted just as they are for a Rust `Job`.

### Application-owned Monty hosts

Monty hosts are application-owned registrations in an immutable `MontyHostRegistry` installed with `Scheduler::with_monty_hosts`. The empty registry registers no application call. `MontyHostHandler: Send + Sync` accepts a `MontyHostCall` containing its validated `MontyHostName`, positional/keyword JSON arguments, schedule name, hook phase, row deadline, and read-only access to the same resolved occurrence environment through `environment_value` / `environment_variables`, and returns `Result<serde_json::Value, CronError>`; matching closures are supported. `MontyHostName::new` validates the identifier and `as_str()` borrows it; registry keys use the same type while registration still accepts strings. Registration rejects invalid identifiers, duplicate names, and reserved `__hook`, `cron_stop`, and `cron_tick` bindings with `InvalidSpec`. Source can invoke registered functions but cannot install or replace handlers. An unregistered name fails with `HOST_UNDEFINED`. Bridge argument conversion and supplied CLI adapter shape rejection fail with `HOST_DENIED`; a custom handler's returned error, including `CronError::InvalidSpec`, records `HOST_CALL_FAILED` after configured-value redaction. Private typed dispatch preserves supplied-adapter errors without parsing custom error prose. The host checks the row deadline before and after a synchronous handler, but cannot preempt arbitrary application code.

Phase B supplies opt-in `sc_compose_run(subcommand, args)` and `atm_run(subcommand, args)` adapters through this same registry. `ScComposeHostConfig` and `AtmHostConfig` select non-empty executable paths (defaults `sc-compose` and `atm`) and working directories (default the daemon directory captured at configuration). Each adapter accepts one command/subcommand string and an optional list of string arguments, with no keyword arguments. It forwards the non-empty command/subcommand followed by those ordered arguments directly as argv, never through a shell. Every command/subcommand is supported; flags including `--root` are forwarded unchanged. Neither adapter forces render arguments or temp-root staging. Scripts choose arguments, not the configured executable or working directory. Both adapters launch an owned asynchronous task using the shared `process::supervise_with_correlation` implementation, with row deadline, process-group termination, and `MAX_HOOK_OUTPUT_BYTES` per stream. The `drive_feed` blocking thread receives the result through a Tokio oneshot `blocking_recv`; it does not drive the runtime. The supervisor waits for child exit and pipe completion together until the row deadline, including when a descendant retains the pipes after the leader exits. Cleanup uses the shared `CHILD_REAP_TIMEOUT` and `CHILD_KILL_FAILED` events. A completed child returns `{stdout, stderr, exit_code}`, including nonzero exits; script code decides how that result affects its hook. A deadline expiration records `TimedOut`; spawn, decoding, and capture-limit failures record stable host errors. The adapters receive the resolved environment snapshot from ADR-RUN-0016. Neither CLI is required when its adapter is unused. `render_template` is not a product requirement; an internal helper may remain an implementation convenience without becoming a mandatory registered host function.

MVP accepts application-supplied Monty source without signatures, a separate script-approval mechanism, or a consumer option enabling such a mechanism. Capability registration and environment policy are enforced independently. In-process Monty and custom Rust handlers retain stack-overflow, allocator-abort, panic, and non-cooperative deadline risks; they are not an isolation boundary for hostile code.

The production `drive_feed` loop dispatches calls by the configured registry. Its cfg(test) entry points drive the same dispatcher. CLI supervision retains process-group kill, per-stream capture caps, and bounded completion under the row deadline. A feed without a CLI registration/call works with neither executable installed. VM time limits remain interpreter-checkpoint based; synchronous custom handlers must cooperate with the deadline. The seven public CronError variants remain unchanged.

Host diagnostics and recovery are single-sourced in [REQ-CRON-0005](requirements.md#req-cron-0005-one-error-enum); no render-specific subcommand rejection or temp-root staging error belongs to the general adapters. Both CLI streams and custom-handler errors pass through the configured-value redaction boundary before scheduled persistence or logging.

```rust
#[async_trait::async_trait]
pub trait Job: Send + Sync {
    async fn run(&self, payload: &serde_json::Value, deadline: std::time::Instant) -> RunOutcome;
    async fn should_stop(&self, payload: &serde_json::Value) -> StopDecision;
}

pub struct CronExpr;

pub struct Scheduler<S, C: Clock, J: JitterSource>;

pub enum RunOutcome {
    Ok,
    Refused(String),
    Failed {
        code: Option<&'static str>,
        message: String,
        recovery: Option<&'static str>,
    },
    TimedOut,
}

pub enum StopDecision {
    Continue,
    Disable(String),
    Delete(String),
}
```

`CronExpr::parse` accepts the schedule strings above. `Scheduler` opens the one schedule table. `StopDecision` is `Continue`, `Disable(String)`, and `Delete(String)`. `Stop` is not a variant. The port copies this enum from beads-cache after sprint b-8 removes the `Stop` alias.

`ScheduleStore` stays an open seam. The landed scheduler is generic:

The framework charter leaves consumer schemas and stores application-owned.
Phase C preserves the bundled schema while proving a custom-store example with
an extra application field. REQ-CRON-0020 separates supported cooperative
providers from the existing caller-owned legacy path. The cron README documents the advertised mode and its
scope forwarding, generation/query and lifecycle responsibilities. No arbitrary
application fields or portable query framework enter the shared core DTOs.

```rust
pub struct Scheduler<S, C: Clock, J: JitterSource>;
```

`S` is the bundled store or any `ScheduleStore`. The bundled store reaches the table through `Storage<CronRow>` and `AtomicStorage`; it is asynchronous and is not a `ScheduleStore`, because a synchronous trait cannot call the asynchronous port without blocking on it. A `ScheduleStore` is synchronous and the scheduler runs its calls on the blocking pool. `ScheduleStore::limits` defaults to `ScheduleLimits::default()` (unlimited). The bundled store returns the ceiling it was opened with. The crosswalk retains this seam with the copy (REQ-CRON-0009). The public module `process` and `PythonHook` also stay public. They are the retained REQ-CRON-0018 supervisor port (`ChildSpec`, `supervise`, and the related supervisor types). That surface is not an sc-runtime HTTP route, MCP tool, or product API.

`Scheduler::new_with_logger(store, clock, jitter, logger)` retains the supplied
generic components and installs scheduler/worker/hook logging. Supplied store
and jitter implementations own their internal logging. Legacy `new` delegates
with the fixed Noop. The store is constructed from a storage handle the consumer supplies, with or without a logger. The generic constructor emits
`cron.scheduler/logger.attached` once; the convenience path does not duplicate
it. No logging wrapper, new component trait, or post-construction setter is
required.

The `0.1.1` injection implementation adds `PythonHook::new_with_logger`
and `process::supervise_with_logger` (returning `CronError`). Legacy hook and
component constructors install a fixed `sc-cron` Noop; both supervisor entry
points return `CronError` with their existing argument lists. `RunCoord` owns the shared Arc used by
`share()`, workers and Monty feeds. `new_with_logger` preserves caller-owned
store, clock and jitter; the storage-handle/SystemJitter construction path shares one Arc
across all built-ins and emits `cron.scheduler/logger.attached` exactly once.
No library path flushes or shuts down the full runtime. Component rejection
preserves zero jitter, skipping of rows with invalid values, process capture, Monty outcomes
and shutdown decisions. The five component rows and both shutdown rows are
verified by `observability_components`; b-16 owns the future child-kill row.

## Public exports

The crate-root exports are listed in `crates/sc-cron/src/lib.rs` and
`boundaries/sc-cron/sc-cron.toml`. Without optional features they are
`Clock`, `CommitAdmission`, `CronError`, `CronExpr`, `CronOperationFuture`,
`CronOperations`, `DEFAULT_RELOAD_POLL`, `DotenvSource`, `DueRun`,
`encode_payload`, `EndedSchedule`, `EndSchedule`, `EnvironmentReferenceError`,
`EnvironmentReferenceRequest`, `EnvironmentReferenceResolver`, `EnvName`,
`EnvOperationRef`, `Generation`, `HookCall`, `HookEnvironment`,
`HookEnvironmentHost`, `HookEvent`, `HookOutput`, `HookStatus`, `HookTarget`,
`JitterSource`, `Job`, `MAX_ENV_VALUE_BYTES`, `MAX_EXPR_LEN`,
`MAX_HOOK_OUTPUT_BYTES`, `MAX_HOOK_SOURCE_BYTES`, `MAX_NAME_LEN`,
`MAX_PAYLOAD_BYTES`, `MAX_TIMEOUT`, `MissedTickPolicy`, `NewSchedule`,
`PersistenceOutcome`, `PythonHook`, `RunFailureParts`, `RunOutcome`, `RunTimeout`, `Schedule`,
`ScheduleId`, `ScheduleLimits`, `ScheduleName`, `SchedulePage`, `ScheduleQuery`,
`ScheduleSelection`, `ScheduleSpec`, `ScheduleStore`, `Scheduler`,
`SCHEMA_VERSION`, `ShutdownBudget`, `ShutdownReport`, `ShutdownStatus`,
the bundled schedule store, `StopDecision`, `StoreError`, `StoreErrorKind`,
`StoreOperationContext`, `StoreOperationSupport`, `SystemClock`, `SystemJitter`,
`Timestamp`, `TransactionOutcome`, `WorkerHandle`, and `WorkerStopControl`,
plus the public modules `consumer_contract`, `observability`, and `process`.

Feature `test-utils` adds `ManualClock`, `SeqJitter`,
`operation_context_probe`, `MAX_ENV_DOCUMENT_BYTES`, `MAX_ENV_DOTENV_SOURCES`,
`MAX_ENV_ENTRIES`, `MAX_ENV_FILE_BYTES`, `MAX_ENV_NAME_BYTES`,
`MAX_ENV_PATH_BYTES`, `MAX_ENV_REFERENCE_BYTES`, and `MAX_ENV_SNAPSHOT_BYTES`.
`MAX_ENV_VALUE_BYTES` remains available without that feature. Feature `monty`
adds `MontyHostRegistry`, `MontyHostHandler`, `MontyHostCall`, `MontyHostName`,
`ScComposeHostConfig`, and `AtmHostConfig`. `HOOK_PROTOCOL`, `is_identifier`,
and `kill_budget` are private implementation items.

A cache-sync adaptor in the consumer repo exposes the sync methods. The schedule row points at one of them. This crate does not know whether that method talks to beads or to Postgres.

## Error

`CronError` is `#[non_exhaustive]` and implements `Display` and `std::error::Error`. Variants: `BadExpression(String)`, `InvalidSpec(String)`, `AlreadyActive(ScheduleName)`, `NotFound(ScheduleName)`, `HookFailed(String)`, `Store(StoreError)`, `Fenced { id, generation }`. Codes: `BAD_EXPRESSION`, `INVALID_SPEC`, `ALREADY_ACTIVE`, `NOT_FOUND`, `HOOK_FAILED`, `STORE_FAILED`, `FENCED`. `StoreError` is this crate's error for the schedule table. It is not the schema crate's `StoreError`. It wraps the storage adapter's error through `Error::source` and uses the code `STORE_FAILED`. The `BadExpression` recovery text tells the caller to use a five-field string, a six-field seconds-first string, or `@hourly` through `@yearly`.

`WorkerHandle::shutdown(deadline)` signals stop, then joins the worker to
physical completion even after the deadline. It returns `false` when that
deadline was missed and retains the existing `shutdown.worker_timeout` and
`shutdown.deadline_exceeded` event contracts. With no Monty feed outstanding,
it cancels and joins remaining cooperative Rust/Python runs without writing
an outcome for those cancellations. With Monty outstanding, those siblings
retain their `TimedOut` outcomes and the feed is joined when it returns.
Removed/replaced cooperative slots are also cancelled and joined. The worker
itself is never aborted by shutdown, so its awaited blocking store call cannot
be detached while retaining a logger Arc. Database lock waits belong to the
storage adapter; custom stores/native work must cooperate. The deadline is not a
promise of forced thread preemption. Callers must await shutdown to completion,
drop their scheduler/store handles, then consume logger shutdown. Dropping the
handle or shutdown future cannot await those joins. Blocking dotenv reads
capture only immutable file/root authorization sets, not the full environment
host or its application resolver, so an abandoned read cannot retain injected
logger handles through that resolver.

`Scheduler::open` is the production path. The store is constructed from a storage handle the consumer supplies, together with a `ScheduleLimits`; `Scheduler::open` returns `CronError::InvalidSpec` when that value does not match the opened store's `limits()`. The comparison is the store this call constructed, not another writer's ceiling. The ceiling is not written into the table. `Scheduler::new` reads the store's limits and does not take a second copy. `Scheduler::limits` reads the same store value, and the store enforces it when a new name is inserted.

## What this crate is not

It does not open Postgres, call beads, or ship an HTTP, MCP, or CLI API. The consumer may add that API and have it insert rows. beads-cache's hook calls beads. Another consumer's hook is the sync method on its adaptor.

The implemented registry builder uses `register(name, handler)`,
`with_sc_compose(ScComposeHostConfig)`, and `with_atm(AtmHostConfig)`, each
returning `Result<MontyHostRegistry, CronError>`. The generated development
example and custom closure setup are in [monty-generated-example.md](monty-generated-example.md).
B17 implements the resolved snapshot above for Python, Monty initialization,
worker/due-run stop and tick, and both CLI children.


### Shared hook environment implementation (B17)

`sc-cron::HookEnvironment` is the validated, canonical schedule policy;
`HookEnvironmentHost` is separately injected daemon authorization. Names use
portable ASCII identifiers and reject ASCII case collisions. Administrator
process-name, exact dotenv-file, and dotenv-root allowlists default empty.
Absolute normalized file paths are authorized after canonicalization, including
nearest-existing-ancestor resolution for missing suffixes. Bounded regular-file
reads run on the blocking pool. The dotenv parser never evaluates shell or
reads ambient values. Application-owned `EnvironmentReferenceResolver` receives
schedule, variable, opaque locator, and row deadline; missing, denied, unavailable
and invalid provider results use fixed value-free `ENV_REFERENCE` diagnostics.

One occurrence resolves daemon → ordered files → Set/Reference/Clear into an
immutable snapshot before stop, then reuses it for tick, Monty initialization,
and both opt-in CLI adapters. Python starts with `ChildEnv::Only`; direct trusted
callers can explicitly choose Inherit. Monty permits only environment OS reads,
including top-level reads, and denies registered application host calls during
initialization. Retained module globals initialize once per generation;
function-time getenv uses the current occurrence. Executables resolve before
child PATH clearing, independently of configured child working directories.
Windows snapshot names are uppercase and getenv lookup ignores case. Rust jobs
retain their application process environment and reject nonempty schedule policy.

Explicit Set values and opaque reference metadata are intentional plaintext
configuration. Resolved process/file/reference values never persist in registry
writes. Runtime details and reasons redact distinct nonempty snapshot values,
longest first, before caps and fixed diagnostic/recovery assembly. Debug exposes
names/kinds/counts only; trusted raw HookOutput fields remain accessible.
Exact replacement mitigates accidental disclosure and does not isolate hostile
source. The complete first-release schema is version 1 with canonical
`hook_environment` default `{"dotenv":[],"variables":{}}`; a schedule table whose columns the initial load
cannot read is rejected without migrating/overwriting. A read of the schedule table that the storage adapter refuses because a stored value cannot be read as the type its column has in the shipped CREATE TABLE text fails as a whole: at the initial load the table is rejected in the same way, and a later read returns the store error with that storage error as its source. A row whose stored values are read as their column types but are invalid is skipped as before.
The library remains general purpose, with open application host registrations,
no signing/approval gates, and no production dependency on sc-compose or ATM.

## Phase C target extension (planned)

ADR-RUN-0018 adds cooperative owned operation/shutdown and bounded query;
ADR-RUN-0019 permits a separate optional command adapter while preserving this
core's no-product-API boundary. The exact planned callable and budget contract
is [compatibility-contract.md](../plans/phase-c/compatibility-contract.md); its `commit_hook` and connection-hook clauses are superseded by REQ-CRON-0020 as amended.
REQ-CRON-0020/0021 preserve the existing schema, three hook targets,
environment policy and generation fencing. No new port or job registry is
required. These are target contracts, not claims of current implementation.

C-1 establishes native CronOperations boxed-future signatures, real child
operation context and non-default test-utils context probe. C-5 implements
the port for Scheduler; no adapter DTO/Envelope enters core. C-1's rusqlite
bundled+hooks baseline is superseded: sc-cron holds no rusqlite or hook dependency
(REQ-CRON-0020 as amended). C-5 has no shared manifest ownership.
The approved admission/outcome decision adds a final producer-side check for
ordinary G and cleanup K. A short controller-state decision is the producer's last step;
never hold that lock during storage/native I/O. An admitted commit may physically
finish late and keeps owned joins. Typed persistence outcomes distinguish
confirmed late commit, rollback and indeterminate; no blind replay or false
not-persisted report. G/K is not a universal fsync/physical-2T guarantee.
Actual state after physical join and no-effects-after-release are required; REQ-CRON-0020 states the one exception, destruction of the async runtime under the bundled store.

Phase C contract amendment (2026-11-04): the temporary nominal logging
contract edge is defaults-off `sc-command 0.2.0`, before `sc-cron 0.2.0`
publication, preserving no-server behavior and deferred upstream logging
cleanup. Initial 0.1.1 release observations remain historical.

### Application-owned context control (C1 QA1 correction)

The existing WorkerStopControl type supplies the worker-independent factory
and explicit application-completion acknowledgement frozen by ADR-RUN-0019
and compatibility-contract.md. C1 owns the real ordinary-feature scope and
notification construction; C5 owns its concrete framework-worker and native
operation integration. No duplicate protocol, scheduler registry or dummy
worker is needed. Applications close their own intake, request stop, join
physical work and acknowledge it; the library cannot verify untracked custom
work. Budget fields stay private and diagnostics remain value-free.
