# sc-cron Requirements

**Status:** Active as of 2026-10-28. The contract is [architecture.md](architecture.md), [ADR-RUN-0013](../architecture.md), [ADR-RUN-0016](../architecture.md), and, from 2026-12-02, [ADR-RUN-0023](../architecture.md) decision 5 and [ADR-RUN-0024](../architecture.md) decision 7: `sc-cron` is a consumer of the storage port and has no store of its own. REQ-CRON-0022 and REQ-CRON-0023 hold the requirements of that change; REQ-CRON-0023 is Active, and REQ-CRON-0022 is Proposed until the items of ADR-RUN-0023 decision 14 are recorded. Sprints `b-3` through `b-17` implement these items.

## REQ-CRON-0001: Workspace member

`crates/sc-cron` is a workspace member, ported from beads-cache
`crates/sc-cron` at `develop`. For the initial release ADR-RUN-0017 permits
only a temporary normal `sc-command` dependency at the shared workspace
version with
`default-features = false` and no features for the canonical port. Canonical
event values remain direct registry `sc-observability-types` imports.
Amended 2026-12-02 (ADR-RUN-0023 decision 11): `sc-cron` also depends on the
workspace crate `sc-storage` and on neither storage adapter.
`sc-runtime` does not name it. The generated daemon may name it only as the
optional `cron` dependency selected by the embedding application; default
generated builds do not link it. Here "name" means a Cargo or other manifest
dependency. Documented wiring may reference the crate in comments and schema
descriptions.

The injection API is packaged at workspace version `0.1.1`, with cron the
fifth public library. Registry types use compatible `1.5.0`, unified to exact
1.5.0 by command's temporary pin. Normal cron enables neither command/server
nor command/test-util; test doubles use dev-dependencies only. The current
local facade is removed during implementation before initial publication.
Capability-proven upstream cleanup removes cron -> command and restores the
original no-sibling boundary. Isolated default/Monty consumers must prove no
axum/rmcp/server leakage; workspace feature unification is not that proof.

## REQ-CRON-0002: Normal crontab strings

A schedule uses a normal crontab string of five fields: minute, hour, day of month, month, and day of week. `*/5 * * * *` means every fifth minute.

## REQ-CRON-0003: Rust, Python, or Monty hook

sc-cron is a general-purpose scheduler for application-defined jobs. A schedule row names an in-process `Job`, a Python module, or `Monty { source }` under optional feature `monty`. Python and Monty receive the `sc-cron.hook.v1` object with `protocol`, `event`, `schedule`, `payload`, and `deadline`. It has no consumer-specific beads, bd-cache, or ATM field. The crate exposes no HTTP route, MCP tool, or binary. The consumer owns that API and configures schedule limits; sc-cron does not read sc-config.

Monty hosts are application-owned registrations in an immutable `MontyHostRegistry` installed with `Scheduler::with_monty_hosts`. The empty registry registers no application call. `MontyHostHandler: Send + Sync` accepts a `MontyHostCall` containing its validated `MontyHostName`, positional/keyword JSON arguments, schedule name, hook phase, and row deadline and returns `Result<serde_json::Value, CronError>`; matching closures are supported. `MontyHostName::new` validates the identifier and `as_str()` borrows it; registry keys use the same type while registration still accepts strings. Registration rejects invalid identifiers, duplicate names, and reserved `__hook`, `cron_stop`, and `cron_tick` bindings with `InvalidSpec`. Source can invoke registered functions but cannot install or replace handlers. An unregistered name fails with `HOST_UNDEFINED`. Bridge argument conversion and supplied CLI adapter shape rejection fail with `HOST_DENIED`; a custom handler's returned error, including `CronError::InvalidSpec`, records `HOST_CALL_FAILED` after configured-value redaction. Private typed dispatch preserves supplied-adapter errors without parsing custom error prose. The host checks the row deadline before and after a synchronous handler, but cannot preempt arbitrary application code.

Phase B supplies opt-in `sc_compose_run(subcommand, args)` and `atm_run(subcommand, args)` adapters through this same registry. `ScComposeHostConfig` and `AtmHostConfig` select non-empty executable paths (defaults `sc-compose` and `atm`) and working directories (default the daemon directory captured at configuration). Each adapter accepts one command/subcommand string and an optional list of string arguments, with no keyword arguments. It forwards the non-empty command/subcommand followed by those ordered arguments directly as argv, never through a shell. Every command/subcommand is supported; flags including `--root` are forwarded unchanged. Neither adapter forces render arguments or temp-root staging. Scripts choose arguments, not the configured executable or working directory. Both adapters share the existing blocking child driver in `monty_compose`, generalized for argv/cwd, with row deadline, process-group termination, and `MAX_HOOK_OUTPUT_BYTES` per stream. They do not call the async `process::supervise` from the blocking feed thread or introduce a runtime/`block_on` bridge. A completed child returns `{stdout, stderr, exit_code}`, including nonzero exits; script code decides how that result affects its hook. A deadline expiration records `TimedOut`; spawn, decoding, and capture-limit failures record stable host errors. The adapters receive the resolved environment snapshot from ADR-RUN-0016. Neither CLI is required when its adapter is unused. `render_template` is not a product requirement; an internal helper may remain an implementation convenience without becoming a mandatory registered host function.

MVP accepts application-supplied Monty source without signatures, a separate script-approval mechanism, or a consumer option enabling such a mechanism. Capability registration and environment policy are enforced independently. In-process Monty and custom Rust handlers retain stack-overflow, allocator-abort, panic, and non-cooperative deadline risks; they are not an isolation boundary for hostile code.

The stop/tick ordering, generation fencing, retained REPL, interpreter-checkpoint VM limits, and joined shutdown behavior remain as specified by ADR-RUN-0013. Host calls use the production `drive_feed` resume loop; the cfg(test) helper is not a separate production path.

## REQ-CRON-0004: One configuration table

Amended 2026-12-02 (ADR-RUN-0023 decision 5 and ADR-RUN-0024 decision 7): the schedule table is created in an application database from the schema spec that `sc-cron` exports, and its rows are written through `Storage<CronRow>`; the sentences 'The bundled store creates one schedule table. A test writes a row without constructing `SqliteWriter`.' are superseded. The table is the configuration. The release-v1 row includes canonical `hook_environment` text with exact empty default `{"dotenv":[],"variables":{}}`; it does not add a second environment or secret table. The crate does not migrate the consumer's other tables. An embedder-supplied row limit counts enabled and disabled rows, and a new name over that limit is `CronError::InvalidSpec`. Every writer that opens one schedule database must pass identical `ScheduleLimits`. The limit is not stored in the table; a writer opened with a different limit, including unlimited, does not enforce another writer's cap.

## REQ-CRON-0005: One error enum

Phase C planned amendment: cooperative operation failures remain CronError::Store
with non-exhaustive StoreErrorKind additions Cancelled, DeadlineExceeded and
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

With feature `monty`, a feed may record `RunOutcome::Failed` or `RunOutcome::TimedOut` instead of returning `CronError`. Stable code tokens appear in `Failed` detail strings as `CODE: message; recovery`. [`RunOutcome::failure_parts`](../../crates/sc-cron/src/run_failure.rs) and [`RunFailureParts`](../../crates/sc-cron/src/run_failure.rs) parse that form for agents and UIs. Host-adapter errors remain internal and do not add a public CronError variant. The inventory matches [architecture.md](architecture.md):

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

## NFR-CRON-0001: Allowed third-party dependencies

This item owns the third-party crates `sc-cron` may depend on. The `allowed_dependencies` list is the normal dependencies: `async-trait`, `chrono`, `cron`, `getrandom`, `process-wrap`, `sc-observability-types`, `serde`, `serde_json`, `tempfile`, `tokio`, and `tracing`. `sc-lint-boundary` accepts only workspace package names, so `monty` and `monty-types` are not entries in that list. Feature `monty` stays optional and is enforced by the `sc-cron-tree-default` and `sc-cron-tree-monty` cargo-tree gates in `sc-lint.toml`: the default tree has no `monty` edge, and `--features monty` links `monty` and `monty-types` only. `monty-pool`, `monty-fs`, and `monty-runtime` are not allowed. Only the temporary defaults-off command contract edge in ADR-RUN-0017
is allowed, and, amended 2026-12-02 (ADR-RUN-0023 decision 11), the workspace crate `sc-storage`; no other workspace crate is allowed, and `rusqlite` is removed from the list. [REQ-RUN-0005](../requirements.md) point 4 points here.

The tool-crate exclusion in REQ-RUN-0005 applies to sc-cron: sc-compose and ATM crates are forbidden in production dependencies/imports; test and benchmark references are permitted. CLI process invocation does not create a crate dependency.

## NFR-CRON-0002: Environment isolation and redaction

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
Amended 2026-12-02 (ADR-RUN-0024 decision 7): the schema version is the
`schema_versions` row of the owner `sc-cron`, not `PRAGMA user_version`.
**OPEN:** whether the structural check stays beside the version check is not
decided (ADR-RUN-0024 decision 10).
The library remains general purpose, with open application host registrations,
no signing/approval gates, and no production dependency on sc-compose or ATM.

## Phase C approved target contract (planned, not implemented)

The following additive requirements describe the approved next release; they
do not claim current implementation or alter Phase B provenance. The existing
core remains free of product HTTP/MCP/CLI APIs. A separate optional standard
command adapter is permitted by ADR-RUN-0019.

## REQ-CRON-0020: Public receiver and cooperative owned shutdown

*Amended 2026-12-02: [ADR-RUN-0023](../architecture.md) decision 5 removes the crate's own rusqlite store, so the words 'bundled' store, schema and SQLite below describe the store that decision removes. The owner decided on 2026-12-03 that the `ScheduleStore` trait is deleted and that the scheduler is `Scheduler<C, J>` over the concrete `CronStorage`; REQ-CRON-0022 (Proposed) supersedes the wording below on the `ScheduleStore` seam.*

*Amended 2026-12-03: [ADR-RUN-0025](../architecture.md) (Proposed) has the stop domain read its grace and cleanup times from an injected clock, and production injects the real clock; the sentence on grace and cleanup deadlines below says so. The architecture ruling of 2026-12-03 is that the stop domain's injected clock is the same `Clock` value the scheduler gets, passed as one argument (ADR-RUN-0025 decision 4).*

The crate exposes the same nominal canonical logging receiver and supporting
values through `sc_cron::observability`; no parallel trait is introduced.
Existing constructors and legacy store implementations remain source compatible.
The open ScheduleStore and generic Scheduler seam permits application-owned
columns/tables through custom stores; bundled-schema preservation does not
forbid consumer schemas or add product fields to Schedule/command DTOs.
Cooperative custom providers must truthfully declare support and forward the
live operation scope, fencing/query semantics and outcome/ownership contract
using their own mechanisms. SQLite-specific callbacks apply to the bundled
SqliteScheduleStore, not to every provider. Legacy/custom integrations may use
the existing caller-owned path with explicitly documented guarantees. The cron
README and isolated external consumer prove one custom field and the chosen
cooperative-or-legacy lifecycle through public scheduling/query/end APIs.
An opt-in cooperative mode rejects unsupported stores before starting work.
It installs one shared operation context before initial load, queue submission,
lock acquisition, reload, decode and all persistence/retry/end paths. Context
checks and provider interruption observe directly mutable
deadlines while blocked. No guard waits indefinitely before consulting context.

Independent stop control closes admission, records only earlier deadlines and
wakes/interrupts operations while an owning join runs. Grace and cleanup are
absolute `std::time::Instant` deadlines in a stop domain that reads its time
from an injected clock; production injects the real clock. Equal deadlines are valid: T=0 cancels immediately and
grants no cleanup-write budget. Physical joins may take time; no literal
zero-duration or arbitrary native/custom-host preemption guarantee is made.
All admitted worker and context-aware command tasks remain physically owned
until completion even if their async waiter is cancelled. The human-approved
commit admission/outcome contract forbids new ordinary commit admission at/after
G and cleanup commit admission at/after K; it does not promise universal physical
commit/fsync completion by those cutoffs. For bundled SQLite, final commit_hook admission briefly
serializes with live stop state/class/generation/real time, releases the
controller mutex before COMMIT/native I/O, and records stop-first/admission-first.
Second stop remains independently callable while the commit path is blocked.
Explicit and implicit writes share the fence. Confirmed committed-late,
confirmed rollback, no-mutation and indeterminate outcomes are typed distinctly;
expiry/Drop cannot imply rollback or not-persisted. No replay of uncertain
mutations or expired-context readback. Bounded separately authorized readback
may reconcile observed state without claiming exactly-once identity. Uncertain
connection state remains owned/quarantined; restore known hooks/TLS baseline
on safe paths. No effects occur after actual physical release. Cleanup expiry
and actual persisted result are reported honestly after join; no bool false
stands for unknown, no instantaneous T=0 join or universal 2T guarantee.
Legacy direct calls remain
caller-owned. Preserve bundled schema, generation fencing, stop-before-tick, existing
Rust/Python/Monty hooks and REQ-CRON-0019 environment policy.

## REQ-CRON-0021: Tracked public operations and bounded schedule query

The standard Scheduler path has finite shared intake for public context-aware
start/end/query roots: default64, validated pre-start capacity 1..=65536,
immediate fixed typed unavailable refusal before registered/queued work when
full. One permit remains owned through actual physical completion even when
its async waiter is dropped. Stop/deadline/cancellation admission is atomic;
no hidden capacity-wait queue or automatic replay. Worker dispatch and restricted
internal cleanup retain separate existing ownership and cannot serve as a
public-command bypass. This completes REQ-CRON-0020's admission promise under
NFR-RUN-0002 and ADR-RUN-0018; it does not alter embedder row limits or impose
this mechanism on custom CronOperations/CronExecutor policy. The Phase C
contract defines exact configuration, reason mapping and causal proof owners.

The scheduler provides async context-aware start, generation-fenced stop and
query operations using the same tracked admission and cancellation protocol.
They are required by standard command execution; transport timeout cannot detach
a blocking mutation. A bounded query supports active/ended/all selection,
optional name, ascending stable id continuation and a positive capped limit.
It reads the existing table; `list_active` alone cannot satisfy this contract.
A legacy store's new capability defaults to a fixed unsupported error. End by
name resolves a specific id/generation and cannot end a replacement generation.
The public object-safe native CronOperations port returns boxed Result futures
for start/end/query with StoreOperationContext; it carries no adapter DTOs.
Scheduler's real implementation belongs to c-5. with_deadline derives a child
sharing stop/admission state and the earliest deadline; no independent registry.
No new job kind, job registry, second database or arbitrary hard-delete command
is implied. Ordinary registration continues through REQ-CRON-0003 APIs.

### C1 application-owned control construction

The ordinary-feature `WorkerStopControl::new()` factory creates a live
operation scope inside its owning Tokio runtime, without a Scheduler,
framework worker or test-utils. Applications implementing CronOperations own
intake, physical work and joins. After requesting stop and physically joining
that work, `finish_application_shutdown()` acknowledges completion and
revokes existing and newly obtained scopes even when G was in the future.
The runtime must remain alive for independent status notifications. A checked
ShutdownBudget has private fields and read-only grace()/cleanup() accessors;
K cannot precede G. Existing framework workers retain WorkerHandle-owned joins.

## REQ-CRON-0022: CronStorage stores schedule rows through Storage<CronRow>

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `CronStorage` is the type of `sc-cron` through which the scheduler reads and writes schedule rows. An adapter is a type that implements `Storage<CronRow>` and `AtomicStorage`. An active row is a schedule row that has no ended time; the enabled flag of a row is a separate column and does not make a row active or not active. The cargo tree of `sc-cron` is the output of `cargo tree -p sc-cron -e normal --prefix none`. `CronError::Store` is the variant of the error enum of `sc-cron` for a storage failure. `StorageError` is the error type of `sc-storage`. A row type is a Rust type that implements `StorageRow`. `sc-runtime-db-sqlite` is the workspace crate that implements the storage traits on SQLite. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. `CronRow` is the row type of one schedule. The schedule row limit is the largest number of schedule rows, given by the embedding application (ADR-RUN-0014). A run-state write is a write of a schedule row's last-run fields by the scheduler. The generation of a schedule row is the integer that each edit of that schedule increases by one. The embedding application is the program that constructs the scheduler. The scheduler is the component of `sc-cron` that runs schedules when they are due.

**MUST statements:**

- `sc-cron` MUST define the row type `CronRow` for the schedule table.
- `CronRow` MUST name the integer column `id` as its one key column.
- `CronStorage` MUST assign the `id` of a new schedule row inside the transaction that inserts it.
- The `id` of a new schedule row MUST be one more than the largest stored `id`.
- The `id` of a new schedule row MUST be 1 when no schedule row is stored.
- `CronStorage` MUST read schedule rows through the `sc-storage` traits of its adapter.
- `CronStorage` MUST write schedule rows through the `sc-storage` traits of its adapter.
- `CronStorage` MUST accept every adapter.
- The scheduler MUST take its `CronStorage` from the embedding application.
- `CronStorage` MUST reject a second active row with the name of an existing active row inside the transaction that would insert it, with `CronError::AlreadyActive`.
- `CronStorage` MUST reject a row over the schedule row limit inside the transaction that would insert it, with `CronError::InvalidSpec`.
- A run-state write whose generation is lower than the generation of the stored row MUST change no row.
- `CronStorage` MUST return `CronError::Store` for a `StorageError` of the kind `Conflict`.
- When a schedule row of the new name exists and is not active, `CronStorage` MUST rewrite that row and insert none.
- A rewritten schedule row MUST keep its `id`.
- When the insert of a schedule row returns a `StorageError` of the kind `Constraint`, `CronStorage` MUST read the active row of that name.
- `CronStorage` MUST return `CronError::AlreadyActive` when that read finds a row.
- When that read finds no row and a schedule row with the assigned `id` is stored, `CronStorage` MUST run the insert transaction again.
- `CronStorage` MUST return `CronError::Store` for an insert that it has run again 3 times and that returns the kind `Constraint` once more.
- `CronStorage` MUST return `CronError::Store` when that read finds no row and no schedule row has the assigned `id`.

**MUST NOT statements:**

- The cargo tree of `sc-cron` MUST NOT list `rusqlite`.
- The cargo tree of `sc-cron` MUST NOT list `sc-runtime-db-sqlite`.
- The cargo tree of `sc-cron` MUST NOT list `sc-runtime-db-sqlx`.
- `sc-cron` MUST NOT call `tokio::task::spawn_blocking` for a `CronStorage` call.
- `sc-cron` MUST NOT delete a schedule row.

### Rationale

Cron is a table defined by a row struct (PRD-CRON-2) with an extension over the base for its own rules (PRD-STO-5). The application passes the storage, so the schedule table lives in the application's database (PRD-CRON-3) on whichever engine it chose. This record uses the bounded read and the count of REQ-STO-0012. Its active-row filter is the operator `IsNull` on the ended time, which REQ-STO-0012 holds (architecture review, 2026-12-02); the schedule table gets no column that repeats that state. The owner decided on 2026-12-03 that the scheduler is `Scheduler<C, J>` over the concrete `CronStorage`, where `C` is its `Clock` and `J` is its `JitterSource`, and that the `ScheduleStore` trait is deleted. The unique `name` column of REQ-CRON-0023 also rejects the second row, so the one-name test of this record shows the outcome and not isolation; the row-limit test with two names fails without serializable isolation. The key of `CronRow` is the integer `id`, as in today's table, because REQ-CRON-0021 pages by ascending id and ends a specific id. The architecture review ruled on 2026-12-02 that `sc-cron` assigns the id inside the insert transaction, so no engine-assigned id is needed. On SQLite the one writer keeps two inserts from reading the same largest id; on Postgres and MySQL the serializable transaction of REQ-STO-0003 does. `sc-cron` deletes no schedule row, so an id is never given twice. On a server engine two inserts can read the same largest id; the primary key on `id` (REQ-CRON-0023) refuses the second, and `CronStorage` runs it again with the next id. Each such rerun follows another insert that succeeded; the bound of 3 reruns ends the loop if an adapter misreports. A name has one row: a row that is not active is rewritten, as `crates/sc-cron/src/sqlite.rs` does today, so an insert meets the unique name only when another caller inserted it first. A constraint other than the unique name is a storage failure, so `CronStorage` reads the name before it reports `AlreadyActive`.

### Success Criteria

**Acceptance Criteria:**

- [ ] The ported one-active-row, row-limit and generation-fencing tests pass with the SQLite adapter.
- [ ] The same three tests pass with the Postgres adapter.
- [ ] A test on the Postgres adapter runs two inserts of an active row of one name, each signalling after its check and waiting for the other's signal before its insert on its first run, and reads one active row after both end.
- [ ] The same test passes on the MySQL adapter.
- [ ] A unit test gives `CronStorage` a `StorageError` of the kind `Conflict` and asserts `CronError::Store`.
- [ ] A unit test gives `CronStorage` a `StorageError` of the kind `Constraint` on an insert with an active row of that name stored, and asserts `CronError::AlreadyActive`.
- [ ] A test per adapter ends a schedule, creates a schedule of the same name, and reads one row of that name, which is active.
- [ ] A test on the Postgres adapter runs two inserts of different names, each signalling after its read of the largest id and waiting for the other's signal before its insert on its first run, and reads two rows with different ids after both end.
- [ ] The same two-id test passes on the MySQL adapter.
- [ ] `rg -i 'delete' crates/sc-cron/src/storage` prints nothing.
- [ ] A test per adapter creates two schedules and reads the ids 1 and 2, ends the first, creates a schedule of its name, and reads the id 1 on that row.
- [ ] A unit test gives `CronStorage` a `StorageError` of the kind `Constraint` on an insert with no row of that name and no row of the assigned `id` stored, and asserts `CronError::Store`.
- [ ] A unit test gives `CronStorage` a `StorageError` of the kind `Constraint` on an insert with a row of the assigned `id` stored and no active row of that name, and asserts that the insert runs again with the next `id`.
- [ ] A unit test gives `CronStorage` the kind `Constraint` on an insert and on each of 3 reruns, with a row of each assigned `id` stored, and asserts `CronError::Store`.
- [ ] A test on the Postgres adapter stores one row fewer than the schedule row limit and runs two inserts of different names, each signalling after its count and waiting for the other's signal before its insert on its first run, and counts as many rows as the schedule row limit after both end.
- [ ] The same row-limit test passes on the MySQL adapter.
- [ ] The cargo tree of `sc-cron` contains none of the three names.
- [ ] `rg spawn_blocking crates/sc-cron/src/storage` prints nothing.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0014
- ADR-RUN-0022

## REQ-CRON-0023: sc-cron ships its schema as a schema spec

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. The composition root is the crate that builds the application: the generated `daemon` crate or the embedding application. `sc-cron` is the workspace crate that holds the cron scheduler. The scheduler is the component of `sc-cron` that runs schedules when they are due. Cron is the scheduler feature of a generated application.

**MUST statements:**

- `sc-cron` MUST export one schema spec whose schema owner is `sc-cron`.
- The schema spec of `sc-cron` MUST carry create statements for SQLite.
- The schema spec of `sc-cron` MUST carry create statements for Postgres.
- The schema spec of `sc-cron` MUST carry create statements for MySQL.
- The create statements of `sc-cron` MUST declare the schedule column `name` unique.
- The create statements of `sc-cron` MUST declare the schedule column `id` as the primary key.
- The target version of the schema spec of `sc-cron` MUST be the text `1`.
- The MySQL create statements of `sc-cron` MUST succeed when they run a second time.
- The composition root MUST register the schema spec of `sc-cron` before it starts the scheduler.

**MUST NOT statements:**

- `sc-cron` MUST NOT execute a schema statement.
- `sc-cron` MUST NOT read or write `PRAGMA user_version`.

### Rationale

Cron is a feature that owns its tables and versions them as its own schema owner, with the library's tools and no migration code of its own (owner, 2026-12-02). Today `sc-cron` creates its table itself and keeps the version in `PRAGMA user_version`, which is one number for the whole database and exists only on SQLite.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test per adapter inserts two schedule rows with one `id` through the adapter and asserts the kind `Constraint` on the second.
- [ ] A test per engine registers the schema spec of `sc-cron` on an empty database and then runs the tests of REQ-CRON-0022. The second half applies when REQ-CRON-0022 becomes Active.
- [ ] A test on MySQL runs the create statements of `sc-cron` twice.
- [ ] `rg 'user_version|CREATE TABLE' crates/sc-cron/src --glob '!schema.rs'` prints nothing.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024
- ADR-RUN-0023

## REQ-CRON-0007: Generation fencing

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schedule is one row of the `sc-cron` schedule table. An active schedule is a schedule whose ended time is not set. The generation of a schedule is the integer stored on its row that names one version of that schedule. A run-state write is a store write that records a run's outcome, the next run time, the end or the disabling of one schedule, and that names the id and the generation of that schedule. Replacing an active schedule is writing a new schedule over the active schedule of the same name with `ScheduleStore::replace_and_set_enabled`.

**MUST statements:**

- A run-state write MUST change no row when its id and generation do not name an active schedule.
- Replacing an active schedule MUST raise its generation by one.

### Rationale

A run that outlives its schedule names an older generation, so its writes never land on a schedule that was restarted or replaced while it ran. The store reports such a write as refused, and the worker then reloads its schedules. The `Fenced` error with the code `FENCED` names this condition.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test replaces an active schedule, makes a run-state write with the old generation, and reads `Ok(false)` and an unchanged row.
- [ ] A test replaces an active schedule and reads the same id with a generation one higher.

## REQ-CRON-0013: Python hook target

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A Python hook is the child process that `sc-cron` starts from the Python module of a schedule for one hook event, `cron.stop` or `cron.tick`. The hook request is the JSON object with the fields `protocol`, `event`, `schedule`, `payload` and `deadline`, whose `protocol` is `sc-cron.hook.v1`. The process group of a Python hook is the Unix process group, or the Windows job object, that `sc-cron` starts it in. An output stream of a Python hook is its standard output or its standard error. `MAX_HOOK_OUTPUT_BYTES` is the constant of `sc-cron` that gives the most bytes kept of one output stream. `CronError::HookFailed` is the variant of the error enum of `sc-cron` with the code `HOOK_FAILED`. A Python hook cannot be started when `sc-cron` cannot create its working directory or cannot spawn its process. The kill budget of a Python hook is the timeout of its schedule, or the time left before the deadline of its run when that is shorter.

**MUST statements:**

- `sc-cron` MUST write the hook request to the standard input of each Python hook.
- `sc-cron` MUST kill the process group of a Python hook when its kill budget ends.
- `sc-cron` MUST keep at most `MAX_HOOK_OUTPUT_BYTES` bytes of each output stream of a Python hook.
- `sc-cron` MUST return `CronError::HookFailed` when a Python hook cannot be started.

### Rationale

The Python target and the Monty target read the same hook request, so one hook module serves both. Killing the process group, and not only the child, ends any process the hook started, so nothing a hook started outlives its run. Capping the timeout by the time left before the run's deadline makes the stop check and the run both end by that deadline.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test runs a Python hook that copies its standard input to a file and reads the hook request with the protocol `sc-cron.hook.v1`.
- [ ] A test runs a Python hook that starts a child process and sleeps past its kill budget, and finds neither process alive after the kill budget ends.

## REQ-CRON-0014: Enabled flag

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schedule is one row of the `sc-cron` schedule table. An active schedule is a schedule whose ended time is not set. The enabled flag of a schedule is the `enabled` column of its row. A disabled schedule is an active schedule whose enabled flag is false. A schedule fires when `sc-cron` starts a run of it. `Scheduler::set_enabled` is the method of the `sc-cron` scheduler that sets the enabled flag of the active schedule of a given name. A worker is the task of a scheduler that starts the runs of its schedules. The reload poll is the interval set with `Scheduler::with_reload_poll`, or `DEFAULT_RELOAD_POLL` when none is set. A reload is one read of every active schedule by a worker. `CronError::NotFound` is the variant of the error enum of `sc-cron` with the code `NOT_FOUND`.

**MUST statements:**

- `Scheduler::set_enabled` MUST return `CronError::NotFound` when no active schedule has the given name.
- The time between two successive reloads of a worker MUST be at most the reload poll.

**MUST NOT statements:**

- A disabled schedule MUST NOT fire.

### Rationale

A schedule can be switched off and on again without rewriting its row, so it keeps its generation, expression and payload while it is off. The store refuses the next-run write of a disabled schedule, which makes a worker that has not yet reloaded, for instance one in another process, reload before it launches. A worker reloads the active schedules at least once per reload poll, 30 seconds by default, so it learns of a change made by another process.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test disables an active schedule, advances the clock past its next run time, and finds no run started.
- [ ] A test calls `Scheduler::set_enabled` with a name that no active schedule has and asserts `CronError::NotFound`.

## REQ-CRON-0015: Five-field expressions

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A five-field expression is a cron expression of five fields: minute, hour, day of month, month and day of week. Crontab day numbering is the numbering in which 0 and 7 are Sunday, 1 is Monday and 6 is Saturday. The day fields of a five-field expression are its day-of-month field and its day-of-week field. A day field is restricted when it is not `*`. A five-field expression fires at the times that it matches. `sc-cron` is the workspace crate that holds the cron scheduler.

**MUST statements:**

- `sc-cron` MUST read the day-of-week field of a five-field expression in crontab day numbering.
- When both day fields of a five-field expression are restricted, `sc-cron` MUST match a day on which either field matches.
- `sc-cron` MUST read the times of a five-field expression in UTC.
- A five-field expression MUST fire at second 0 of each minute that it matches.

### Rationale

REQ-CRON-0002 lets a schedule use a normal crontab string. The six- and seven-field grammar of the `cron` library counts Sunday as 1, so a five-field expression read with that grammar would run a day late. Crontab matches a day when the day of month or the day of week matches if both are restricted, and an operator who writes a crontab string expects that meaning. Five-field expressions are read in UTC.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test parses `0 0 * * 0` and `0 0 * * 7` and finds that the next run of each from a Saturday is the following Sunday.
- [ ] A test parses `0 0 13 * 5` and finds next runs on a Friday that is not the 13th and on a 13th that is not a Friday.

## REQ-CRON-0017: Batch flag changes

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schedule is one row of the `sc-cron` schedule table. The enabled flag of a schedule is the `enabled` column of its row. `ScheduleStore` is the schedule-store trait of `sc-cron`. `ScheduleStore::set_enabled_many` is its method that sets the enabled flags of a list of named active schedules. `ScheduleStore::replace_and_set_enabled` is its method that writes one schedule with its enabled flag and sets the enabled flags of a list of other named active schedules. A flag change is one enabled flag that one of these methods sets. The writes of `ScheduleStore::replace_and_set_enabled` are the write of its schedule and its flag changes. A store transaction is one transaction of the storage behind a `ScheduleStore`.

**MUST statements:**

- `ScheduleStore::set_enabled_many` MUST make all of its flag changes in one store transaction.
- `ScheduleStore::replace_and_set_enabled` MUST make all of its writes in one store transaction.

### Rationale

A caller that keeps at most one of several schedules enabled needs another connection to see every flag of the list change at once, or none; separate calls would show a moment with two enabled. REQ-BDC-0720 calls these two methods. They are primitives of the store, not a lock between two rows inside `sc-cron`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `ScheduleStore::set_enabled_many` with a list that names one schedule that is not active, and finds no flag of the list changed.
- [ ] A test calls `ScheduleStore::replace_and_set_enabled` with a list that names one schedule that is not active, and finds neither the written schedule nor any flag of the list changed.

## REQ-CRON-0018: Public child-process supervisor

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `sc_cron::process` is the public module of `sc-cron` that runs one child process for a caller. `supervise` is the function of that module that starts a child process from a `ChildSpec` and waits for it until a caller-given expiry. The expiry is the future that the caller passes to `supervise`. The process group of a child is the Unix process group, or the Windows job object, that `supervise` starts it in. The returned future is the future that a call to `supervise` returns. A child is reaped when `supervise` has collected its exit status. A child is done when its output pipes are closed and it has exited. `sc-cron` is the workspace crate that holds the cron scheduler.

**MUST statements:**

- `sc_cron::process` MUST export the function `supervise`.
- `sc_cron::process` MUST export the type `ChildSpec`.
- `supervise` MUST kill the process group of its child when the expiry completes before the child is done.
- `supervise` MUST kill the process group of its child when the returned future is dropped before the child is reaped.

### Rationale

The Python hook target runs on this supervisor, and a caller that runs a child process of its own, such as a post-sync hook, can use the same one. Killing the process group, and not only the child, ends any process that the child started. A caller is not required to use this module.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test outside the crate calls `sc_cron::process::supervise`.
- [ ] A test supervises a child that starts a grandchild and sleeps, completes the expiry first, and finds neither process alive after `supervise` returns.
