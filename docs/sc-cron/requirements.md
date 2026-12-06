# sc-cron Requirements

**Status:** Phase-h (2026-12-06, PRD revision 3): REQ-CRON-0101..0112 define the thin, async-only scheduler over sc-invoke (ADR-RUN-0025); the schedule row limit is ADR-RUN-0014. REQ-CRON-0001 and 0005 remain active; the other earlier records are retired and kept for history.

## REQ-CRON-0001: sc-cron is a workspace member layered on sc-runtime

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** pyr  

### Requirement Statement

**MUST statements:**

- The workspace manifest MUST list `sc-cron` in its `members` array.

**MUST NOT statements:**

- The `Cargo.toml` of the `sc-runtime` crate MUST NOT list `sc-cron` as a dependency.

### Rationale

sc-cron is an independent crate layered on sc-runtime (phase-g plan decision 5), so sc-runtime builds without it.

### Success Criteria

**Acceptance Criteria:**

- [ ] The workspace manifest lists `sc-cron` in its `members` array.
- [ ] The `sc-runtime` crate's `Cargo.toml` has no `sc-cron` dependency entry.

## REQ-CRON-0002: Normal crontab strings

**Status:** Retired (2026-12-06, superseded by REQ-CRON-0102 — phase-h PRD)

A schedule uses a normal crontab string of five fields: minute, hour, day of month, month, and day of week. `*/5 * * * *` means every fifth minute.

## REQ-CRON-0003: Rust, Python, or Monty hook

**Status:** Retired (2026-12-06, superseded by REQ-INV-0001..0008, REQ-MINV-0001..0004 — phase-h PRD)

sc-cron is a general-purpose scheduler for application-defined jobs. A schedule row names an in-process `Job`, a Python module, or `Monty { source }` under optional feature `monty`. Python and Monty receive the `sc-cron.hook.v1` object with `protocol`, `event`, `schedule`, `payload`, and `deadline`. It has no consumer-specific beads, bd-cache, or ATM field. The crate exposes no HTTP route, MCP tool, or binary. The consumer owns that API and configures schedule limits; sc-cron does not read sc-config.

Monty hosts are application-owned registrations in an immutable `MontyHostRegistry` installed with `Scheduler::with_monty_hosts`. The empty registry registers no application call. `MontyHostHandler: Send + Sync` accepts a `MontyHostCall` containing its validated `MontyHostName`, positional/keyword JSON arguments, schedule name, hook phase, and row deadline and returns `Result<serde_json::Value, CronError>`; matching closures are supported. `MontyHostName::new` validates the identifier and `as_str()` borrows it; registry keys use the same type while registration still accepts strings. Registration rejects invalid identifiers, duplicate names, and reserved `__hook`, `cron_stop`, and `cron_tick` bindings with `InvalidSpec`. Source can invoke registered functions but cannot install or replace handlers. An unregistered name fails with `HOST_UNDEFINED`. Bridge argument conversion and supplied CLI adapter shape rejection fail with `HOST_DENIED`; a custom handler's returned error, including `CronError::InvalidSpec`, records `HOST_CALL_FAILED` after configured-value redaction. Private typed dispatch preserves supplied-adapter errors without parsing custom error prose. The host checks the row deadline before and after a synchronous handler, but cannot preempt arbitrary application code.

Phase B supplies opt-in `sc_compose_run(subcommand, args)` and `atm_run(subcommand, args)` adapters through this same registry. `ScComposeHostConfig` and `AtmHostConfig` select non-empty executable paths (defaults `sc-compose` and `atm`) and working directories (default the daemon directory captured at configuration). Each adapter accepts one command/subcommand string and an optional list of string arguments, with no keyword arguments. It forwards the non-empty command/subcommand followed by those ordered arguments directly as argv, never through a shell. Every command/subcommand is supported; flags including `--root` are forwarded unchanged. Neither adapter forces render arguments or temp-root staging. Scripts choose arguments, not the configured executable or working directory. Both adapters launch an owned asynchronous task using the shared `process::supervise_with_correlation` implementation, with row deadline, process-group termination, and `MAX_HOOK_OUTPUT_BYTES` per stream. The `drive_feed` blocking thread receives the result through a Tokio oneshot `blocking_recv`; it does not drive the runtime. The supervisor waits for child exit and pipe completion together until the row deadline, including when a descendant retains the pipes after the leader exits. Cleanup uses the shared `CHILD_REAP_TIMEOUT` and `CHILD_KILL_FAILED` events. A completed child returns `{stdout, stderr, exit_code}`, including nonzero exits; script code decides how that result affects its hook. A deadline expiration records `TimedOut`; spawn, decoding, and capture-limit failures record stable host errors. The adapters receive the resolved environment snapshot from ADR-RUN-0016. Neither CLI is required when its adapter is unused. `render_template` is not a product requirement; an internal helper may remain an implementation convenience without becoming a mandatory registered host function.

MVP accepts application-supplied Monty source without signatures, a separate script-approval mechanism, or a consumer option enabling such a mechanism. Capability registration and environment policy are enforced independently. In-process Monty and custom Rust handlers retain stack-overflow, allocator-abort, panic, and non-cooperative deadline risks; they are not an isolation boundary for hostile code.

The stop/tick ordering, generation fencing, retained REPL, interpreter-checkpoint VM limits, and joined shutdown behavior remain as specified by ADR-RUN-0013. Host calls use the production `drive_feed` resume loop; the cfg(test) helper is not a separate production path.

## REQ-CRON-0004: Schedule table created by the application

**Status:** Retired (2026-12-06, superseded by REQ-CRON-0101 — phase-h PRD)
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-cron MUST export the SQLite create statement of the `sc_cron_schedule` table as the public string constant `SQLITE_SCHEMA`.

### Rationale

The application creates and updates its tables from one management point, so sc-cron supplies the text and the application runs it (PRD-CRON-2, PRD-CRON-3).

### Success Criteria

**Acceptance Criteria:**

- [ ] The sc-cron crate exposes the SQLite `sc_cron_schedule` create statement as the text constant `SQLITE_SCHEMA`.

## REQ-CRON-0005: One error enum

Phase C planned amendment: cooperative operation failures remain CronError::Store
with non-exhaustive StoreErrorKind additions CapacityExhausted, Cancelled, DeadlineExceeded and
Indeterminate, and optional typed TransactionOutcome accessor. No second error
enum/channel or raw SQL/provider prose is added. DeadlineExceeded may carry
confirmed committed-late evidence and must not trigger automatic retry;
Indeterminate never asserts rollback/not-persisted. Existing legacy variants,
stable top-level codes and row outcomes remain unchanged. REQ-CRON-0020 and
ADR-RUN-0018 govern the exact admission/persistence report policy.

Fallible library entry points return `CronError`, including both
`process::supervise` and `process::supervise_with_logger`, which return
`Result<Captured, CronError>`. The variants are `BadExpression`, `InvalidSpec`, `AlreadyActive`, `NotFound`, `HookFailed`, `Store`, and `Fenced`, with codes `BAD_EXPRESSION`, `INVALID_SPEC`, `ALREADY_ACTIVE`, `NOT_FOUND`, `HOOK_FAILED`, `STORE_FAILED`, and `FENCED`.

Application-implemented callback protocols retain their documented results.
`EnvironmentReferenceResolver::resolve` returns the value-free
`EnvironmentReferenceError::{Denied, Unavailable}` protocol; sc-cron maps
those failures or a missing reference to fixed `ENV_REFERENCE` outcomes.
Provider prose is never a second public library error channel.

With feature `monty`, a feed may record `RunOutcome::Failed` or `RunOutcome::TimedOut` instead of returning `CronError`. The `Failed { code, message, recovery }` variant carries an optional static code, owned message and optional static recovery. [`RunOutcome::failure_parts`](../../crates/sc-cron/src/run_failure.rs) returns a borrowed [`RunFailureParts`](../../crates/sc-cron/src/run_failure.rs) view without parsing; its message omits a phase prefix. Display and stored text retain `CODE: message; recovery`. A leading `stop check: ` is a phase prefix before the code only for `HOST_REPLY` and `HOOK_FAILED`; every other code precedes the complete message. Storage decodes known static codes and exact fixed recovery suffixes; unknown historical codes and any decoded layout that would change bytes remain opaque message text, with no code or recovery field. Dynamic recovery text remains in the message. Stored bytes round-trip unchanged; arbitrary application code/recovery fields may decode as opaque text rather than retaining typed identity. Host-adapter errors remain internal and do not add a public CronError variant. The inventory matches [architecture.md](architecture.md):

| Condition | Code | `RunOutcome` | Operator recovery |
|---|---|---|---|
| Bridge argument conversion or supplied CLI adapter shape rejected before execution | `HOST_DENIED` | `Failed` | Fix the call's JSON conversion or the supplied adapter's documented argument shape. |
| Custom application handler returns an error, including `InvalidSpec` | `HOST_CALL_FAILED` | `Failed` | Fix the application handler; configured environment values are redacted from the recorded detail. |
| CLI executable missing or not runnable | `HOST_SPAWN` | `Failed` | Fix the configured executable path or install the external CLI. |
| CLI output is invalid UTF-8 or exceeds the per-stream cap | `HOST_OUTPUT` | `Failed` | Return bounded UTF-8 stdout and stderr. |
| CLI exits nonzero | — | Script receives result | Inspect `exit_code` and bounded `stderr`; the adapter does not turn an application CLI result into an automatic hook failure. |
| Undefined name | `HOST_UNDEFINED` | `Failed` | Fix hook source; that name is not defined. |
| Monty `OsCall` other than `Getenv` or `GetEnviron` | `HOST_OS` | `Failed` — detail names the operation | Use the configured host registry and Getenv/GetEnviron; other OS operations remain denied. |
| Allowlisted daemon variable is not Unicode or exceeds the value cap | `ENV_PROCESS_INVALID` | `Failed` — value-free detail | Restart the daemon with a bounded UTF-8 value or remove the name from the allowlist. |
| `.env` path outside daemon policy | `ENV_FILE_DENIED` | `Failed` — value-free detail | Authorize the canonical file/root or remove the schedule source. |
| Required `.env` file missing | `ENV_FILE_MISSING` | `Failed` — value-free detail | Restore the absolute file or mark the source optional. |
| `.env` file invalid | `ENV_FILE_INVALID` | `Failed` — value-free detail | Fix the bounded data-file syntax. Shell expansion is not supported. |
| Reference missing or resolver failed | `ENV_REFERENCE` | `Failed` — value-free detail | Configure the daemon resolver and restore the referenced value. |
| Resolved entry-count or encoded-block limit exceeded | `ENV_SNAPSHOT_LIMIT` | `Failed` — value-free detail | Remove variables or reduce values before retrying. |
| Monty raises during the feed | `HOST_RAISED` | `Failed` | The detail is the exception message. |
| `cron_stop` return value is not a valid stop reply | `HOST_REPLY` | `Failed` — detail is `stop check: HOST_REPLY:` then the parse error | Fix hook source; return an object with string `"action"` (`continue`, `disable`, or `delete`) and a non-empty `"reason"` when disabling or deleting. |
| Monty feed task join failed (cancelled blocking-pool task) | `FEED_TASK_FAILED` | `Failed` | Retry the run; if it persists, inspect blocking-pool capacity and hook source. |
| Monty feed task panicked (worker join) | `FEED_JOIN_FAILED` | `Failed` | Fix the panic in the hook or host and retry the schedule. |
| Monty due task panicked or was cancelled | `DUE_JOIN_FAILED` | `Failed` | Retry the schedule; if it persists, inspect the Monty due task and hook source. |
| Monty due path used for a non-Monty hook | `MONTY_RESOLVE` | `Failed` | Run this row on its Rust or Python target, or set `HookTarget::Monty`. |
| `cron_tick` returned a stop action (disable/delete) | `MONTY_TICK` | `Failed` | Return normally from `cron_tick`; disable and delete belong in `cron_stop`. |
| After the CLI returns, host `Instant` exceeds the row budget |  | `TimedOut`, session dropped | Reduce CLI work or raise the row deadline; the VM clock was paused during the host call. |
| Monty feed-time-limit while the VM is executing (not during the host suspend) |  | `TimedOut` | Interpreter checkpoints govern VM execution; host handlers use the row deadline. |

Host-deadline paths record bare `RunOutcome::TimedOut` with no code token in the stored outcome.

## REQ-CRON-0019: Explicit Python and Monty hook environment

**Status:** Retired (2026-12-06, superseded by REQ-INV-0004, REQ-CRON-0109 — phase-h PRD)

Python and Monty schedule rows share one `HookEnvironment`; existing
constructors default it to empty. A daemon-scoped `HookEnvironmentHost` names
which daemon-process variables may be inherited, authorizes absolute `.env`
files or canonical roots, and supplies an optional reference resolver. The
generated administrator config exposes empty-by-default `allow_process`,
`allow_dotenv_files`, and `allow_dotenv_roots` arrays. Every
host default is empty. The crate never infers or captures an invoking caller's
environment. The generated daemon passes a prebuilt host policy into scheduler
composition so an application-provided resolver is preserved.

Reference resolution receives the schedule name, variable name, opaque
reference, and row deadline. The provider returns only `Denied`, `Unavailable`,
missing, or a value; sc-cron emits no provider prose. Resolution is bounded by
the row deadline, and expiration is `RunOutcome::TimedOut` before hook source
runs.

The schedule environment contains ordered absolute `.env` sources followed
by name-keyed `Set`, `Reference`, or `Clear` operations. One immutable map is
resolved before `cron.stop` and reused for `cron.tick`: allowlisted daemon
values, then files in declaration order, then schedule operations. Explicit
set values are canonical plaintext schedule data. Daemon, file, and reference
values are never persisted. A non-empty environment on a Rust row is invalid;
trusted Rust jobs keep their existing `Job` interface.

Reference locators are non-secret plaintext registry metadata; only their
resolved values remain external. Every intermediate/final map has at most 128
entries, every stored/resolved value is at most 16 KiB, and the encoded final
block is at most 32,000 UTF-8 bytes. Per-source oversize failures and aggregate
`ENV_SNAPSHOT_LIMIT` failures are value-free.

Python starts with exactly the resolved map rather than the daemon's complete
environment. Monty source initialization and hook feeds answer `Getenv` and
`GetEnviron` from the same map with ordinary absent/default behavior; every
other OS call remains denied. Both sc_compose_run and atm_run children receive that map
and do not inherit the daemon environment. sc-cron never mutates the daemon
process environment. Full semantics, limits, file authorization, and the
release-v1 schema baseline are [ADR-RUN-0016](../architecture.md).

Every hook/provider-controlled failure detail or stop reason has each distinct
non-empty resolved value replaced with `[REDACTED_ENV]` before byte capping and
before fixed codes/recovery, outcomes, events, traces, or persisted reasons are
assembled. Stable text, metadata, and the canonical environment configuration
write are exempt; deliberate set values remain plaintext schedule data. Python
output, Monty exception/return text, and both CLI adapters' stdout/stderr are included. Trusted
direct callers may read raw public `HookOutput` fields, but `HookOutput` debug
formatting omits their contents. This exact-value replacement mitigates
accidental propagation; trusted hooks can transform or exfiltrate values and
remain outside an untrusted-code boundary.

## NFR-CRON-0001: sc-cron links no database client

**Status:** Retired (2026-12-06, superseded by REQ-CRON-0101 — phase-h PRD)  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** pyr  

### Requirement Statement

**MUST NOT statements:**

- The normal dependency tree of `sc-cron` MUST NOT contain a database client crate.

### Rationale

Cron keeps its rows in the application's database through the storage traits and opens no database of its own (PRD-CRON-2, PRD-CRON-3).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-cron -e normal` lists no database client crate.

## NFR-CRON-0002: Environment isolation and redaction

**Status:** Retired (2026-12-06, superseded by REQ-INV-0004, REQ-CRON-0110 — phase-h PRD)

Environment names use `[A-Za-z_][A-Za-z0-9_]*`. Construction, persistence,
row decode, and execution enforce 256 bytes per name, 16 `.env` sources, 128 entries, 16 KiB per stored/resolved
value, 4 KiB per reference locator/path, a 32,000-byte encoded final block, a
256 KiB canonical document, and a 1 MiB dotenv file. Names,
paths, values, and references are UTF-8 and NUL-free; ASCII case-fold name
collisions are rejected on every platform. An allowlisted non-Unicode daemon
value fails as `ENV_PROCESS_INVALID`. `.env` files are bounded UTF-8 data
files: no interpolation, command substitution, duplicate names, or NUL.
Canonical path authorization follows symlinks before checking an exact
file/root policy; authorization precedes missing classification. Lookup and
enumeration preserve spelling on Unix; Windows runtime keys are uppercased for
both Python and Monty and lookup is case-insensitive, while stored config keeps
the original spelling. Python, sc-compose, and ATM executables are resolved before
child `PATH` is cleared: basenames use daemon launch `PATH`/Windows `PATHEXT`,
absolute paths are retained, and relative paths with components use the
daemon current directory captured when hook/host configuration is built.

Set values, resolved values, file contents, and reference strings are never
copied from those sources into configuration `Debug`, scheduled errors,
recovery text, `RunOutcome`, tracing, canonical events, or persisted stop
reasons. Stable metadata that happens to equal a short value is not rewritten.
`ChildEnv`, `ChildSpec`, and `PythonHook` use value-free custom `Debug` just
like the environment model. Direct `HookOutput` field access is the sole
trusted raw-output exception. Tests make Python,
Monty, both CLI adapter, and resolver paths echo canaries and prove redaction, positive
delivery, and absence of a non-allowlisted daemon secret. Resolution performs
file I/O off the async hot path, holds no store connection or synchronous lock
across await, and calls no `std::env::set_var` or `std::env::remove_var`.

The implemented registry builder uses `register(name, handler)`,
`with_sc_compose(ScComposeHostConfig)`, and `with_atm(AtmHostConfig)`, each
returning `Result<MontyHostRegistry, CronError>`. The generated development
example and custom closure setup are in [monty-generated-example.md](monty-generated-example.md).
The b-16 child environment is explicitly empty; the resolved-snapshot text
above is the b-17 successor contract.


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
source. The complete first-release SQLite schema is version 1 with canonical
`hook_environment` default `{"dotenv":[],"variables":{}}`; semantic schema checks
reject incompatible unreleased development tables without migrating/overwriting.
The library remains general purpose, with open application host registrations,
no signing/approval gates, and no production dependency on sc-compose or ATM.

## Phase C approved target contract (planned, not implemented)

The following additive requirements describe the approved next release; they
do not claim current implementation or alter Phase B provenance. The existing
core remains free of product HTTP/MCP/CLI APIs. A separate optional standard
command adapter is permitted by ADR-RUN-0019.

## REQ-CRON-0020: Schedule store on the storage traits, sync and async per feature

**Status:** Retired (2026-12-06, superseded by REQ-CRON-0101; sc-cron is async only, ADR-RUN-0025 — phase-h PRD)
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- With the cargo feature `async` enabled, sc-cron MUST export the trait `AsyncStore`.
- With the cargo feature `blocking` enabled, sc-cron MUST export the trait `ScheduleStore`.
- `CronStorage` MUST implement `AsyncStore`.
- With the cargo feature `blocking` enabled, `BlockingCronStorage` MUST implement `ScheduleStore`.
- `BlockingCronStorage` MUST take its adapter as `BlockingStorageQuery<CronRow> + BlockingAtomicStorage`.

### Rationale

Async and blocking cron stores use the application storage adapter (plan items 6 and 6b).

### Success Criteria

**Acceptance Criteria:**

- [ ] Each feature exports its store trait and corresponding implementation.
- [ ] The blocking constructor requires the storage adapter bounds.

## REQ-CRON-0021: Bounded schedule queries

**Status:** Retired (2026-12-06, superseded by REQ-STO-0103; operator `list` is bounded by the row limit, ADR-RUN-0014 — phase-h PRD)
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr


### Requirement Statement

**MUST statements:**

- A schedule query method MUST return no more rows than the supplied `ScheduleQuery` specifies in `limit`.
- A schedule query method MUST return rows in ascending schedule id order.
- A schedule query method MUST return only rows selected by the supplied `ScheduleQuery`.

### Rationale

A caller reads matching schedules one bounded page at a time.

### Success Criteria

**Acceptance Criteria:**

- [ ] Query matching schedules across pages and assert the row limit, ascending ids and selected rows.

## REQ-CRON-0101: A schedule is one row in the app's database

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each schedule MUST occupy one `Schedule` row.
- The scheduler MUST store each `Schedule` row through `sc_storage::Writer<Schedule>`.

**MUST NOT statements:**

- sc-cron MUST NOT depend on a database client crate.

### Rationale

Cron keeps its rows in the application's database through the storage traits and opens no database of its own (PRD-CRON-2, PRD-CRON-3).

### Success Criteria

**Acceptance Criteria:**

- [ ] A schedule written with `add` and read back with `list` has the same field values, against the SQLite adapter and an in-memory test adapter.

## REQ-CRON-0102: add accepts atm-core's cron grammar and rejects anything else

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `add` MUST accept a cron expression with six fields and seconds as the first field.
- `add` MUST accept a cron expression with seven fields, seconds first and year last.
- `add` MUST accept `@hourly`.
- `add` MUST accept the alias `@daily`.
- `add` MUST accept the alias `@weekly`.
- `add` MUST accept the alias `@monthly`.
- `add` MUST accept the alias `@yearly`.
- When the cron expression does not use the required grammar, including any five-field expression, `add` MUST return `InvalidCron`.
- When the cron expression does not use the required grammar, including any five-field expression, `add` MUST store no schedule row.

### Rationale

The cron grammar is the same as atm-core's: the `cron` crate, with no jitter (phase-h PRD section 2, Cron grammar).

### Success Criteria

**Acceptance Criteria:**

- [ ] `0 */5 * * * *` succeeds.
- [ ] `*/5 * * * *` returns `InvalidCron` and `list` is unchanged.

## REQ-CRON-0103: add rejects a job no registered invoker accepts

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When no invoker is registered for the job's kind, `add` MUST return `Invoke(UnknownKind)`.
- When no invoker is registered for the job's kind, `add` MUST write no row.
- When invoker validation fails, `add` MUST return the invoker's `validate` error.
- When invoker validation fails, `add` MUST write no row.

### Rationale

A schedule that cannot run is refused when it is added, not when it is due.

### Success Criteria

**Acceptance Criteria:**

- [ ] With only `ProcessInvoker` registered, adding a `monty` job returns `UnknownKind`.

## REQ-CRON-0104: Every schedule can be listed, removed, enabled and disabled

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `list` MUST return every schedule.
- `list` MUST order the returned schedules by `name`.
- `remove` MUST delete the schedule with the supplied id if it exists.
- For an unknown id, `remove` MUST return `NotFound`.
- `set_enabled` MUST set `enabled` on the schedule with the supplied id if it exists.
- For an unknown id, `set_enabled` MUST return `NotFound`.

### Rationale

Every schedule can be enabled and disabled (phase-h PRD section 2, Enable/disable); these methods are the cron commands. `list` is unpaged because the schedule row limit bounds it (ADR-RUN-0014).

### Success Criteria

**Acceptance Criteria:**

- [ ] After `set_enabled(id, false)`, `list` shows `enabled = false`.

## REQ-CRON-0105: run invokes each enabled schedule when due, skipping overlaps

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each schedule row MUST store `next_due_at`, the schedule's next due time.
- `add` MUST initialize `next_due_at` to the first occurrence strictly after the add time.
- When `set_enabled(id, true)` enables a disabled schedule, it MUST set `next_due_at` to the first occurrence strictly after the call time.
- `run` MUST start one run when an enabled schedule reaches `next_due_at` with no run in progress.
- For a run that the scheduler loop starts, `run` MUST store the first due time after the current time in `next_due_at` before the invocation completes.
- When the clock reaches `next_due_at` while the preceding run of that schedule remains in progress, `run` MUST set `next_due_at` to the first due time after the current time.
- When the clock reaches `next_due_at` while the preceding run of that schedule remains in progress, `run` MUST skip starting a run.

**MUST NOT statements:**

- `run` MUST NOT invoke a disabled schedule.

### Rationale

One persisted watermark drives normal, skipped and missed occurrences, and gives new and re-enabled schedules an explicit starting point. Overlap has one rule: skip a due time while the previous run is still going (phase-h PRD section 2, Overlap). One `run` loop owns a schedule table; two loops on one table may duplicate runs, which is acceptable (phase-h PRD section 2, Panics and crashes).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a manual clock advanced one minute at a time for 3 minutes, `0 * * * * *` runs 3 times.
- [ ] With a run held open by the test, the next due time is skipped and `next_due_at` moves past it.
- [ ] A schedule added at 12:00:30 has `next_due_at` 12:01:00.
- [ ] A disabled schedule runs 0 times.

## REQ-CRON-0106: A schedule that missed due times runs once

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- If an enabled schedule's stored `next_due_at` is past when the scheduler starts or the clock jumps forward, `run` MUST invoke the schedule once for all missed due times.

### Rationale

After a restart, a schedule that missed one or more times runs once (phase-h PRD section 2, Downtime). Because `next_due_at` is persisted and REQ-CRON-0105 advances it past the current time on each run, this holds for a schedule that never ran before the restart too.

### Success Criteria

**Acceptance Criteria:**

- [ ] A manual clock jumped 10 minutes yields 1 run of a `0 * * * * *` schedule.
- [ ] A schedule added, never run, and read by a new `run` 10 minutes after its first due time runs once.

## REQ-CRON-0107: trigger runs a schedule now

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `trigger` MUST execute the selected schedule using the run operation specified by REQ-CRON-0108.
- If the invocation succeeds, `trigger` MUST return the invocation's `Output`.
- If the invocation fails, `trigger` MUST wrap the invocation error in `CronError::Invoke`.

**MUST NOT statements:**

- `trigger` MUST NOT change the schedule's `next_due_at`.

### Rationale

An operator can run a schedule on demand without moving its schedule. Triggered and scheduled runs share one run operation, so their effects cannot drift apart.

### Success Criteria

**Acceptance Criteria:**

- [ ] `trigger` on an `echo {}` job returns `[{}]` and sets `last_run_at`.

## REQ-CRON-0108: One run operation records each result and gives it to the app

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- The scheduler MUST use a single run operation for both due runs and manually triggered runs.
- The run operation MUST obtain the environment specified in REQ-CRON-0109.
- After obtaining the environment successfully, the run operation MUST invoke the job.
- When the run completes, the run operation MUST write `last_run_at` as the completion time.
- After each failed run, the run operation MUST set the schedule row's `last_error` to the run error.
- After each successful run, the run operation MUST set the schedule row's `last_error` to none.
- After writing `last_run_at` and `last_error`, the run operation MUST call `CronApp::on_result` with the run's `Result<Output, InvokeError>`.
- When writing `last_run_at` or `last_error` fails, the run operation MUST still call `CronApp::on_result` with the run's result.
- `trigger` MUST return `CronError::Storage` if writing either run-state field fails.

**MUST NOT statements:**

- sc-cron MUST NOT persist the output lines returned by a hook.

### Rationale

Cron does not store hook output; it passes it to the app, which parses the lines as actions (phase-h PRD section 2, Cron output). Completion (`last_run_at`, `last_error`) is recorded separately from the occurrence (`next_due_at`, REQ-CRON-0105), which the run operation does not touch.

### Success Criteria

**Acceptance Criteria:**

- [ ] A failing job leaves `last_error.kind = Exited` and the app receives the same error.
- [ ] With a test adapter that fails the result write, `trigger` returns `CronError::Storage` and the app still receives the run result.

## REQ-CRON-0109: Each run gets the environment the app builds

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Before each run, sc-cron MUST call `CronApp::env` for that schedule.
- When `CronApp::env` succeeds, sc-cron MUST pass the returned environment to `invoke`.
- When `CronApp::env` fails, sc-cron MUST record the error as the run's result.

**MUST NOT statements:**

- When `CronApp::env` fails, sc-cron MUST NOT start the job.

### Rationale

The app supplies a function that builds each run's environment (phase-h PRD section 2, Environment).

### Success Criteria

**Acceptance Criteria:**

- [ ] Two schedules receive different `env` maps from a test app and their children print them.

## REQ-CRON-0110: Runs are logged unless the app turns logging down

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- With a log receiver supplied and `LogLevel::All` selected, sc-cron MUST emit exactly one log event per run.
- Each event emitted at `LogLevel::All` MUST contain the schedule id.
- Each event emitted at `LogLevel::All` MUST contain the outcome kind.
- Each event emitted at `LogLevel::All` MUST contain the run duration.
- At `LogLevel::Errors`, sc-cron MUST emit events only for failed runs.
- At `LogLevel::Off`, sc-cron MUST emit no events.

**MUST NOT statements:**

- sc-cron MUST NOT include environment values in log events.
- The run log MUST NOT contain output lines returned by the hook.

### Rationale

Logging defaults to all; the app can set errors-only or off, and benchmarks run with off (phase-h PRD section 2, Cron output). The log receiver is the app's `sc_command::SharedCanonicalLog`; this record is the one place the event content and levels are defined.

### Success Criteria

**Acceptance Criteria:**

- [ ] A recording receiver sees 2 events for 2 runs at `All`.
- [ ] A recording receiver sees 1 event for one failure at `Errors`.
- [ ] A recording receiver sees 0 events at `Off`.

## REQ-CRON-0111: Shutdown cancels and joins

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the token supplied to `run` requests cancellation, the scheduler loop MUST cancel each invocation still in progress.
- After the token supplied to `run` requests cancellation, the scheduler loop MUST wait for each in-progress invocation to finish before returning.
- After cancellation and completion of all in-progress invocations, `run` MUST return.

### Rationale

Shutdown is cancel and join (phase-h PRD section 2, Shutdown).

### Success Criteria

**Acceptance Criteria:**

- [ ] With two runs held open by the test, firing the token returns only after both report `Cancelled`.

## REQ-CRON-0112: sc-cron never names Monty

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST NOT statements:**

- The `sc-cron` crate MUST NOT depend on the `monty` crate under any Cargo feature.
- The `sc-cron` crate MUST NOT depend on the `monty-types` crate under any Cargo feature.
- The `sc-cron` crate MUST NOT depend on the `monty-invoke` crate under any Cargo feature.

### Rationale

sc-cron and monty-invoke never depend on each other, and sc-cron never names Monty (phase-h PRD section 3).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-cron --all-features -e normal,build,dev` lists none of them.
