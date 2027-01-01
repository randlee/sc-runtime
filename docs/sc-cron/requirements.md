# sc-cron Requirements

Phase-h (2026-12-06, PRD revision 3): REQ-CRON-0101..0112 define the thin, async-only scheduler over sc-invoke (ADR-RUN-0025); the schedule row limit is in ADR-RUN-0025. REQ-CRON-0001 and 0005 remain; superseded records were deleted (Rand, 6 Dec 2026 16:09).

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

## REQ-CRON-0005: One error enum

**Status:** Proposed  
**Version:** 0.6.0
**Created:** 2026-10-25  
**Last Updated:** 2026-12-27
**Owner:** arch-ai  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `CronError` is the enum `sc-cron`
declares with `sc_error::error_codes!`. It no longer wraps
`sc_invoke::InvokeError` or `sc_storage::StorageError`: the `Invoke` and
`Storage` variants and their `From` implementations are removed, and an
`sc-invoke` or `sc-storage` error passes on as `sc_error::Error` through `?`.
The remaining variants carry the same values as named fields: `InvalidCron`
the cron expression, `ScheduleNotFound` the schedule id, `LimitReached` the `limit`.

Amended 2026-12-27 (decision D84): the `sc_error::error_codes!` invocation in
`crates/sc-cron/src/codes.rs` declares these wire codes. `ARGUMENT` redeclares
sc-error's standard class under the same name; sc-cron declares no class named
`INVALID_INPUT`.

Amended 2026-12-27 (decision D89): `CRON.NOT_FOUND` uses class `NOT_FOUND`,
the same wire name as sc-command's status-table entry, so it maps to HTTP 404;
sc-cron declares no class named `SCHEDULE_MISSING`.

Amended 2026-12-27 (decision D89 amendment): the variant `NotFound` is renamed
`ScheduleNotFound`; the wire code `CRON.NOT_FOUND` and class `NOT_FOUND` are unchanged.

| Wire code | Field | Class | Severity | Message | Hint |
|---|---|---|---|---|---|
| `CRON.INVALID_CRON` | `expression` | `ARGUMENT` (sc-error standard) | Error | ``invalid cron expression `{expression}` `` | Correct the cron expression. |
| `CRON.NOT_FOUND` | `id: i64` | `NOT_FOUND`: "The requested resource does not exist." | Error | `schedule {id} not found` | Use an existing schedule id. |
| `CRON.LIMIT_REACHED` | `limit: u64` | `CONFLICT`: "The operation conflicts with the current state; it may succeed if retried later." | Error | `schedule limit {limit} reached` | Remove a schedule before adding another. |

**MUST statements:**

- Each fallible public sc-cron method MUST return `Result<_, CronError>` or `Result<_, sc_error::Error>`.
- `CronError` MUST be the enum that the `sc_error::error_codes!` invocation of sc-cron declares.
- `CronError` MUST have exactly the variants `InvalidCron`, `ScheduleNotFound` and `LimitReached`.
- An sc-cron method that receives an `sc-invoke` or `sc-storage` error MUST return it as `sc_error::Error` through `?`.

### Rationale

sc-cron keeps one error enum (phase-h PRD section 6 keeps REQ-CRON-0005). PRD revision 3.1 locks its variants to the scratch sc-cron at 1dd4710 (draft PR #305) and PRD section 4; the earlier variants and run-outcome codes belonged to the scheduler that ADR-RUN-0025 removes.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `sc_error::error_codes!` declaration of `CronError` lists exactly the rows `INVALID_CRON` (cron expression), `NOT_FOUND` (schedule id) and `LIMIT_REACHED` (`limit: u64`), and `crates/sc-cron/src` has no hand-written `enum CronError`.
- [ ] Every public method of `Cron` that can fail returns `Result<_, CronError>` or `Result<_, sc_error::Error>`.
- [ ] `crates/sc-cron/src` contains no `impl From<sc_invoke::InvokeError>`, no `impl From<sc_storage::StorageError>` and no `map_err` from either type; a test makes the invoker fail and asserts the returned `sc_error::Error` has the `sc-invoke` code.
- [ ] `crates/sc-cron/src/codes.rs` declares each wire code with the class, severity, message and hint in the table above, and declares no class named `INVALID_INPUT` and no class named `SCHEDULE_MISSING`.

## Phase C approved target contract (planned, not implemented)

The following additive requirements describe the approved next release; they
do not claim current implementation or alter Phase B provenance. The existing
core remains free of product HTTP/MCP/CLI APIs. A separate optional standard
command adapter was permitted by a Phase C decision that phase-h removes (ADR-RUN-0025).

## REQ-CRON-0101: A schedule is one row in the app's database

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-31
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each schedule MUST occupy one `Schedule` row.
- `Schedule::TABLE` MUST be `sc_cron_schedules`.
- The scheduler MUST store each `Schedule` row through `sc_storage::Writer<Schedule>`.

**MUST NOT statements:**

- sc-cron MUST NOT have a normal (non-dev) dependency on a database client crate. Dev-dependencies used only by its tests, such as the SQLite adapter for the acceptance criterion below, are permitted. Amended 2026-12-07.

### Rationale

Cron keeps its rows in the application's database through the storage traits and opens no database of its own (PRD-CRON-2, PRD-CRON-3). The table name is `sc_cron_schedules` (arch-ai 2026-12-06); the scratch name `scratch_schedules` was a sketch artifact.

Saved environment, working directory, and source persistence are specified separately in REQ-CRON-0122.

### Success Criteria

**Acceptance Criteria:**

- [ ] A schedule written with `add` and read back with `list` has the same field values except that environment maps are compared by names only (no map values are exposed), against the SQLite adapter and an in-memory test adapter.

## REQ-CRON-0102: add accepts seconds-first cron fields and rejects any expression outside the required grammar

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `add` MUST accept a cron expression with six fields and seconds as the first field.
- `add` MUST accept a cron expression with seven fields, seconds first and year last.
- When the cron expression does not use the required grammar, including any five-field expression, `add` MUST return `InvalidCron`.
- When the cron expression does not use the required grammar, including any five-field expression, `add` MUST store no schedule row.

### Rationale

The cron grammar is sc-cron's own: croner 5 on jiff 1.x, with seconds required, year optional, and the options `alternative_weekdays`, `dom_and_dow` and `sloppy_ranges`, and with no jitter (phase-h PRD section 2, Cron grammar; amended 2026-12-10). atm-core will inherit this grammar from sc-cron. Amended 2026-12-10: this replaces the `cron` crate. Its intended differences from `cron` 0.17 are that full weekday names such as `Sunday` are rejected, and that `L` (last day) and `#` (nth weekday) are accepted. The five aliases are in REQ-CRON-0113.

### Success Criteria

**Acceptance Criteria:**

- [ ] `0 */5 * * * *` succeeds.
- [ ] `*/5 * * * *` returns `InvalidCron` and `list` is unchanged.

## REQ-CRON-0113: add accepts the five cron aliases

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `add` MUST accept each cron alias.

### Rationale

Split from REQ-CRON-0102 on 2026-12-10 so that each record holds at most four statements; the obligations are unchanged. The aliases are part of the required grammar (phase-h PRD section 2, Cron grammar).

### Success Criteria

**Acceptance Criteria:**

- [ ] Each of `@hourly`, `@daily`, `@weekly`, `@monthly` and `@yearly` succeeds.

## REQ-CRON-0103: add rejects a job no registered invoker accepts

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `CronError` no longer wraps
sc-invoke errors ([REQ-CRON-0005](requirements.md)), so the unknown-kind
failure is an `sc_error::Error` instead of `Invoke(UnknownKind)`.

**MUST statements:**

- When no invoker is registered for the job's kind, `add` MUST return an `sc_error::Error` carrying the sc-invoke `UnknownKind` code.
- When no invoker is registered for the job's kind, `add` MUST write no row.
- When invoker validation fails, `add` MUST return the invoker's `validate` error.
- When invoker validation fails, `add` MUST write no row.

### Rationale

A schedule that cannot run is refused when it is added, not when it is due.

### Success Criteria

**Acceptance Criteria:**

- [ ] With only `ProcessInvoker` registered, adding a `monty` job returns an `sc_error::Error` carrying the sc-invoke `UnknownKind` code, and `list` returns no row for it.

## REQ-CRON-0104: Every schedule can be listed, removed, enabled and disabled

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (decision D89 amendment): `NotFound` is renamed `ScheduleNotFound`.

**MUST statements:**

- `list` MUST return every schedule.
- `list` MUST order the returned schedules by `name`.
- `remove` MUST delete the schedule with the supplied id if it exists.
- For an unknown id, `remove` MUST return `ScheduleNotFound`.
- `set_enabled` MUST set `enabled` on the schedule with the supplied id if it exists.
- For an unknown id, `set_enabled` MUST return `ScheduleNotFound`.

### Rationale

Every schedule can be enabled and disabled (phase-h PRD section 2, Enable/disable); these methods are the cron commands. `list` is unpaged because the schedule row limit bounds it (ADR-RUN-0025).

### Success Criteria

**Acceptance Criteria:**

- [ ] After `set_enabled(id, false)`, `list` shows `enabled = false`.

## REQ-CRON-0105: Each schedule stores its next due time from an explicit starting point

**Status:** Active
**Version:** 0.4.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each schedule row MUST store `next_due_at`, the schedule's next due time.
- `add` MUST initialize `next_due_at` to the first occurrence strictly after the add time.
- When `set_enabled(id, true)` enables a disabled schedule, it MUST set `next_due_at` to the first occurrence strictly after the call time.

### Rationale

One persisted watermark drives normal, skipped and missed occurrences, and gives new and re-enabled schedules an explicit starting point. Amended 2026-12-07, wording amended 2026-12-10: a valid expression with no future occurrence, such as a finite year already past, is still accepted by `add` (REQ-CRON-0102); `next_due_at` then holds the maximum representable timestamp (jiff `Timestamp::MAX`) to mean no next occurrence. Split on 2026-12-10 with obligations unchanged: starting a due run is REQ-CRON-0114, advancing after a start is REQ-CRON-0115, and overlap is REQ-CRON-0116.

### Success Criteria

**Acceptance Criteria:**

- [ ] A schedule added at 12:00:30 has `next_due_at` 12:01:00.

## REQ-CRON-0114: run starts each enabled schedule when due

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `run` MUST start one run when an enabled schedule reaches `next_due_at` with no run in progress.

**MUST NOT statements:**

- `run` MUST NOT invoke a disabled schedule.
- `run` MUST NOT start a run for a schedule whose cron expression has no occurrence after the current time.

### Rationale

Split from REQ-CRON-0105 on 2026-12-10; the obligations are unchanged. One `run` loop owns a schedule table; two loops on one table may duplicate runs, which is acceptable (phase-h PRD section 2, Panics and crashes). Amended 2026-12-07: a valid expression with no future occurrence, such as a finite year already past, is accepted by `add` (REQ-CRON-0102) but never started by `run`. `trigger` (REQ-CRON-0107) is unaffected.

### Success Criteria

**Acceptance Criteria:**

- [ ] With a manual clock advanced one minute at a time for 3 minutes, `0 * * * * *` runs 3 times.
- [ ] A disabled schedule runs 0 times.
- [ ] A schedule whose expression's last occurrence is in year 2020, added at a manual clock in 2023, is never started by `run`.

## REQ-CRON-0115: run advances next_due_at when it starts a run

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the scheduler loop starts a run, `run` MUST store the first due time after the current time in `next_due_at`.
- `run` MUST complete that store of `next_due_at` before the invocation completes.

### Rationale

Split from REQ-CRON-0105 on 2026-12-10; the obligations are unchanged.

### Success Criteria

**Acceptance Criteria:**

- [ ] With `0 * * * * *` and a run held open by the test that `run` started at 12:00:00 on a manual clock, `next_due_at` is 12:01:00 before that run completes.

## REQ-CRON-0116: run skips a due time while the previous run is in progress

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the clock reaches `next_due_at` while the preceding run of that schedule remains in progress, `run` MUST set `next_due_at` to the first due time after the current time.
- When the clock reaches `next_due_at` while the preceding run of that schedule remains in progress, `run` MUST skip starting a run.

### Rationale

Split from REQ-CRON-0105 on 2026-12-10; the obligations are unchanged. Overlap has one rule: skip a due time while the previous run is still going (phase-h PRD section 2, Overlap).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a run held open by the test, the next due time is skipped and `next_due_at` moves past it.

## REQ-CRON-0106: A schedule that missed due times runs once

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the scheduler starts and an enabled schedule's `next_due_at` has passed, `run` MUST invoke that schedule once for all of its missed due times.
- When the clock jumps forward past an enabled schedule's `next_due_at`, `run` MUST invoke that schedule once for all of its missed due times.

### Rationale

After a restart, a schedule that missed one or more times runs once (phase-h PRD section 2, Downtime). Because `next_due_at` is persisted and REQ-CRON-0115 advances it past the current time on each run (REQ-CRON-0116 when a run is still in progress), this holds for a schedule that never ran before the restart too.

### Success Criteria

**Acceptance Criteria:**

- [ ] A manual clock jumped 10 minutes yields 1 run of a `0 * * * * *` schedule.
- [ ] A schedule added, never run, and read by a new `run` 10 minutes after its first due time runs once.

## REQ-CRON-0107: trigger runs a schedule now

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R2): `CronError::Invoke` is removed (REQ-CRON-0005); an invocation error passes on as `sc_error::Error` through `?`.

**MUST statements:**

- `trigger` MUST execute the selected schedule using the run operation specified by REQ-CRON-0108.
- If the invocation succeeds, `trigger` MUST return the invocation's `Output`.
- If the invocation fails, `trigger` MUST return the invocation error as `sc_error::Error` through `?`.

**MUST NOT statements:**

- `trigger` MUST NOT change the schedule's `next_due_at`.

### Rationale

An operator can run a schedule on demand without moving its schedule. Triggered and scheduled runs share one run operation, so their effects cannot drift apart.

### Success Criteria

**Acceptance Criteria:**

- [ ] `trigger` on an `echo {}` job returns `[{}]` and sets `last_run_at`.

## REQ-CRON-0108: One run operation serves due and triggered runs

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R2): `CronError::Storage` is removed (REQ-CRON-0005); a failed run-state write passes on as `sc_error::Error` through `?`.

Split 2026-12-27 (ruling pyr, phase-m): recording the run state moved to REQ-CRON-0118, handing the result to the app to REQ-CRON-0119, and a failed write and hook output to REQ-CRON-0120.

**MUST statements:**

- The scheduler MUST use a single run operation for both due runs and manually triggered runs.
- The run operation MUST obtain the environment specified in REQ-CRON-0109.

### Rationale

Cron does not store hook output; it passes it to the app, which parses the lines as actions (phase-h PRD section 2, Cron output). Completion (`last_run_at`, `last_error`) is recorded separately from the occurrence (`next_due_at`, REQ-CRON-0105), which the run operation does not touch.

### Success Criteria

**Acceptance Criteria:**

- [ ] A due run and a `trigger` call of the same schedule both run through the one run operation and receive the REQ-CRON-0109 environment.

## REQ-CRON-0118: The run operation records each run's completion

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 from REQ-CRON-0108 (ruling pyr, phase-m). Amended 2026-12-27 (owner, phase-m, decision D14): `last_error` stores the sc-error/1 document of the run error.

**MUST statements:**

- When the run completes, the run operation MUST write `last_run_at` as the completion time.
- After each failed run, the run operation MUST set the schedule row's `last_error` to the sc-error/1 document of the run error.
- After each successful run, the run operation MUST set the schedule row's `last_error` to none.

### Rationale

Completion (`last_run_at`, `last_error`) is recorded separately from the occurrence (`next_due_at`, REQ-CRON-0105), which the run operation does not touch.

### Success Criteria

**Acceptance Criteria:**

- [ ] A failing process job leaves `last_error` holding an sc-error/1 document whose `code` is the code of `InvokeError::Exited`; a following successful run clears `last_error` and updates `last_run_at`.

## REQ-CRON-0119: The run operation gives each result to the app

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 from REQ-CRON-0108 (ruling pyr, phase-m). Amended 2026-12-27 (owner, phase-m, decision D2): the run's error reaches the app as `sc_error::Error`.

**MUST statements:**

- After writing `last_run_at` and `last_error`, the run operation MUST call `CronApp::on_result` with the run's `Result<Output, sc_error::Error>`.
- When writing `last_run_at` or `last_error` fails, the run operation MUST still call `CronApp::on_result` with the run's result.

### Rationale

Cron does not store hook output; it passes it to the app, which parses the lines as actions (phase-h PRD section 2, Cron output).

### Success Criteria

**Acceptance Criteria:**

- [ ] A failing job delivers the same error to the app that REQ-CRON-0118 records.
- [ ] With a test adapter that fails the result write, the app still receives the run result.

## REQ-CRON-0120: A failed run-state write reaches the caller; hook output is not kept

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 from REQ-CRON-0108 (ruling pyr, phase-m).

**MUST statements:**

- `trigger` MUST return the storage error as `sc_error::Error` if writing either run-state field fails.

**MUST NOT statements:**

- sc-cron MUST NOT persist the output lines returned by a hook.

### Rationale

`CronError::Storage` is removed (REQ-CRON-0005, ANC-002), so the storage error passes on through `?`. Hook output belongs to the app (phase-h PRD section 2, Cron output).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a test adapter that fails the result write, `trigger` returns an `sc_error::Error` carrying the adapter's storage code.
- [ ] After a run, the schedule row holds no hook output lines.


## REQ-CRON-0109: Each run gets the environment resolved from its source, passthrough and saved map

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-31
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Before invoking a schedule's job on each run, sc-cron MUST resolve the source environment through the registered `EnvSource` selected by the schedule's source name, where a schedule that names no source selects the reserved `map` selector, which supplies an empty source environment.
- When environment resolution succeeds, sc-cron MUST pass to `invoke` the merged environment whose entries follow REQ-INV-0018 precedence, with later layers taking precedence: source environment; daemon environment entries selected by `env_passthrough`; the job's saved map.
- When environment resolution fails, sc-cron MUST use the typed environment error as the run's result for delivery through `CronApp::on_result` under REQ-CRON-0119.

**MUST NOT statements:**

- When environment resolution fails, sc-cron MUST NOT invoke the schedule's job.

### Rationale

D9 replaces the per-job CronApp::env callback with an EnvSource registered once and selected by name; CronApp::env is removed (D13.7, D9 A-2). Environment merging follows REQ-INV-0018: for cron the precedence is source < passthrough < job env. Result notification follows REQ-CRON-0119. A schedule with no named source dispatches with the reserved `map` selector: it gets only its saved map plus passthrough and never falls back to the invoker kind's default source (D18, D32).

### Success Criteria

**Acceptance Criteria:**

- [ ] Two schedules selecting different registered sources receive their respective environments before invocation.
- [ ] A schedule naming no source receives only its passthrough entries and saved map, with no entries from the invoker kind's default source.
- [ ] A source failure produces a typed run error delivered to on_result, with zero job invocations.

## REQ-CRON-0110: Runs are logged unless the app turns logging down

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- At `LogLevel::All` with a log receiver supplied, sc-cron MUST emit exactly one log event for each run.
- Each event emitted at `LogLevel::All` MUST contain the schedule id.
- Each event emitted at `LogLevel::All` MUST contain the outcome kind: the text `Ok` when the run succeeded, and otherwise the wire code of the run's `sc_error::Error` (`error.code().wire()`, for example `INVOKE.TIMED_OUT` or `CRON.INVALID_CRON`). Amended 2026-12-27 (decision D84).
- Each event emitted at `LogLevel::All` MUST contain the run duration.
- Each event emitted at `LogLevel::All` MUST contain the output lines returned by the hook.
- At `LogLevel::Errors`, sc-cron MUST emit events only for failed runs.
- Each event emitted at `LogLevel::Errors` MUST contain the run error.
- At `LogLevel::Off`, sc-cron MUST emit no events.
- At `LogLevel::All` and `LogLevel::Errors`, a scheduler failure that is not a run (a storage error while recording a run, a job task that fails to join) MUST be emitted as one error event containing the failure. Such an event is not a run event and is not counted against the one-event-per-run rule. Amended 2026-12-07 (architect ruling on run-faw6.9).
- The generated daemon MUST pass its sc-observability canonical log to `Cron::with_log`.
- When its configuration sets no `cron.log_level`, the generated daemon MUST select `LogLevel::All`.
- When `cron.log_level` is `errors`, the generated daemon MUST select `LogLevel::Errors`.
- When `cron.log_level` is `off`, the generated daemon MUST select `LogLevel::Off`.
- When `cron.log_level` is `all`, the generated daemon MUST select `LogLevel::All`.

**MUST NOT statements:**

- sc-cron MUST NOT include environment values in log events.

### Rationale

Cron logs the lines a hook returns instead of storing them (REQ-CRON-0108). Logging defaults to all; the app can set errors-only or off, and benchmarks run with off (phase-h PRD section 2, Cron output). The log receiver is the app's `sc_command::observability::SharedCanonicalLog`; this record is the one place the event content and levels are defined. The scaffolded daemon is set up to log with the sc-observability logger injected (Rand, 6 Dec 2026 16:09).

### Success Criteria

**Acceptance Criteria:**

- [ ] A recording receiver sees 2 events for 2 runs at `All`.
- [ ] A recording receiver sees 1 event for one failure at `Errors`, and that event contains the run error.
- [ ] At `All`, a run whose hook returns two lines produces an event that contains both lines.
- [ ] A recording receiver sees 0 events at `Off`.
- [ ] At `All`, a successful run produces an event whose outcome kind is `Ok`, and a failing run produces an event whose outcome kind is its error's wire code (`error.code().wire()`).
- [ ] A daemon generated with its default configuration emits one cron run event for each run to its sc-observability log.

## REQ-CRON-0111: Shutdown cancels and joins within a bounded grace

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-07
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- When the token supplied to `run` requests cancellation, the scheduler loop MUST cancel each invocation still in progress.
- After the token supplied to `run` requests cancellation, the scheduler loop MUST wait for in-progress invocations to finish for at most a fixed grace of 5 seconds.
- `run` MUST return when every in-progress invocation has finished or the grace has elapsed, whichever is first. An invocation still unfinished at that point gets no result update, no `on_result` callback and no run-log entry.

### Rationale

Shutdown is cancel and join (phase-h PRD section 2, Shutdown). The join is bounded because a Monty invocation cannot be interrupted mid-turn, so an unbounded join could keep shutdown waiting forever (architect ruling on run-faw6.12, 2026-12-07, delegated authority 01M989K30TMXXK6RY9SEKNTGMV). Amended 2026-12-07.

### Success Criteria

**Acceptance Criteria:**

- [ ] With two runs held open by the test, firing the token returns only after both report `Cancelled`.
- [ ] With one invocation that ignores cancellation, `run` returns once the grace elapses on a paused clock, and that invocation has no result update.

## REQ-CRON-0112: sc-cron never names Monty

**Status:** Active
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

## REQ-CRON-0117: Public timestamp type

**Status:** Active
**Version:** 0.6.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `sc_cron::Timestamp` MUST be a public type alias for `jiff::Timestamp`.

### Rationale

Version 0.6.0 replaced the previous chrono timestamp type with `jiff::Timestamp`, a breaking change for callers.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile test asserts that `sc_cron::Timestamp` and `jiff::Timestamp` are the same type, for example by passing a `jiff::Timestamp` where `sc_cron::Timestamp` is expected.

### Implementation Notes

Implemented at `crates/sc-cron/src/lib.rs`: `pub type Timestamp = jiff::Timestamp;`.

## NFR-CRON-0003: sc-cron's crates.io dependencies

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Source: architect decision D36 (phase-m, 2026-12-27); the list is the `[dependencies]` table of `crates/sc-cron/Cargo.toml` plus `sc-error`, whose version requirement is owned by [REQ-RUN-0708](../requirements.md). The workspace crates `sc-cron` depends on, and its forbidden edges, are owned by [REQ-RUN-0005](../requirements.md).

| Crate | Version requirement | Features |
|---|---|---|
| `async-trait` | `>=0.1` | default |
| `jiff` | `1` | `serde` |
| `croner` | `5` | `default-features = false`, `jiff` |
| `serde` | `>=1` | `derive` |
| `serde_json` | `>=1` | default |
| `tokio` | `>=1` | `macros`, `rt`, `sync`, `time` |
| `tokio-util` | `>=0.7` | `rt` |
| `sc-observability-types` | `>=1.5.0` | default |
| `sc-error` | `>=0.2.0` | default |

**MUST statements:**

- The crates.io entries of the `[dependencies]` table of `crates/sc-cron/Cargo.toml` MUST be exactly the crates of the table above.
- Each of these entries MUST have the version requirement that the table above lists for it.
- Each of these entries MUST enable exactly the features that the table above lists for it.

### Rationale

REQ-RUN-0005 owns the edges between workspace crates and leaves each crate's third-party list to that crate's own requirement; this item is that list for `sc-cron`. A fixed list keeps a new dependency from entering the scheduler without a record change.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-cron/Cargo.toml`: the `[dependencies]` entries other than `sc-invoke`, `sc-storage` and `sc-command` are exactly the crates of the table, each with the listed version requirement and features.
- [ ] `cargo metadata --format-version 1 --no-deps` reports, for `sc-cron`'s normal dependencies from crates.io, exactly the crates and `req` values of the table.
