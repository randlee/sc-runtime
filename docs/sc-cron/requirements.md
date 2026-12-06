# sc-cron Requirements

Phase-h (2026-12-06, PRD revision 3): REQ-CRON-0101..0112 define the thin, async-only scheduler over sc-invoke (ADR-RUN-0025); the schedule row limit is ADR-RUN-0014. REQ-CRON-0001 and 0005 remain active; the other earlier records are superseded; superseded records that did not parse were deleted (Rand, 6 Dec 2026 14:40).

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

## REQ-CRON-0004: Schedule table created by the application

**Status:** Superseded  
**Superseded By:** REQ-CRON-0101  
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST statements:**

- sc-cron MUST export the SQLite create statement of the `sc_cron_schedule` table as the public string constant `SQLITE_SCHEMA`.

### Rationale

The application creates and updates its tables from one management point, so sc-cron supplies the text and the application runs it (PRD-CRON-2, PRD-CRON-3).

### Success Criteria

**Acceptance Criteria:**

- [ ] The sc-cron crate exposes the SQLite `sc_cron_schedule` create statement as the text constant `SQLITE_SCHEMA`.

## REQ-CRON-0005: One error enum

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-10-25  
**Last Updated:** 2026-12-06  
**Owner:** arch-ai  

### Requirement Statement

**MUST statements:**

- Each fallible public sc-cron method MUST return `CronError` as its error type.
- `CronError` MUST have the variant `InvalidCron(String)`.
- `CronError` MUST have the variant `Invoke(sc_invoke::InvokeError)`.
- `CronError` MUST have the variant `NotFound(ScheduleId)`.
- `CronError` MUST have the variant `Storage(sc_storage::StorageError)`.
- `CronError` MUST have the variant `LimitReached { limit: u64 }`.
- `CronError` MUST have no variant other than these five.
- `CronError` MUST implement `From<sc_storage::StorageError>` producing the `Storage` variant.
- `CronError` MUST implement `From<sc_invoke::InvokeError>` producing the `Invoke` variant.

### Rationale

sc-cron keeps one error enum (phase-h PRD section 6 keeps REQ-CRON-0005). PRD revision 3.1 locks its variants to the scratch sc-cron at 1dd4710 (draft PR #305) and PRD section 4; the earlier variants and run-outcome codes belonged to the scheduler that ADR-RUN-0025 removes.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `CronError` declaration lists exactly the five variants above.
- [ ] Every public method of `Cron` that can fail returns `Result<_, CronError>`.

## NFR-CRON-0001: sc-cron links no database client

**Status:** Deprecated  
<!-- superseded by REQ-CRON-0101 (phase-h PRD) -->
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** pyr  

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST NOT statements:**

- The normal dependency tree of `sc-cron` MUST NOT contain a database client crate.

### Rationale

Cron keeps its rows in the application's database through the storage traits and opens no database of its own (PRD-CRON-2, PRD-CRON-3).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-cron -e normal` lists no database client crate.

## Phase C approved target contract (planned, not implemented)

The following additive requirements describe the approved next release; they
do not claim current implementation or alter Phase B provenance. The existing
core remains free of product HTTP/MCP/CLI APIs. A separate optional standard
command adapter was permitted by a Phase C decision that phase-h removes (ADR-RUN-0025).

## REQ-CRON-0020: Schedule store on the storage traits, sync and async per feature

**Status:** Superseded  
**Superseded By:** REQ-CRON-0101  
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

Superseded on 2026-12-06 by the phase-h PRD: sc-cron is async only, ADR-RUN-0025.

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

**Status:** Superseded  
**Superseded By:** REQ-STO-0103  
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

Superseded on 2026-12-06 by the phase-h PRD: operator `list` is bounded by the row limit, ADR-RUN-0014.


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
- When the scheduler loop starts a run, `run` MUST store the first due time after the current time in `next_due_at`.
- `run` MUST complete that store of `next_due_at` before the invocation completes.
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

- When the scheduler starts and an enabled schedule's `next_due_at` has passed, `run` MUST invoke that schedule once for all of its missed due times.
- When the clock jumps forward past an enabled schedule's `next_due_at`, `run` MUST invoke that schedule once for all of its missed due times.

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

- sc-cron MUST call `CronApp::env` for a schedule before each run of that schedule.
- When `CronApp::env` succeeds, sc-cron MUST pass the returned environment to `invoke`.
- When `CronApp::env` fails, sc-cron MUST record the error as the run's result.

**MUST NOT statements:**

- When `CronApp::env` returns an error, sc-cron MUST NOT invoke the schedule's job.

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

- At `LogLevel::All` with a log receiver supplied, sc-cron MUST emit exactly one log event for each run.
- Each event emitted at `LogLevel::All` MUST contain the schedule id.
- Each event emitted at `LogLevel::All` MUST contain the outcome kind.
- Each event emitted at `LogLevel::All` MUST contain the run duration.
- At `LogLevel::Errors`, sc-cron MUST emit events only for failed runs.
- At `LogLevel::Off`, sc-cron MUST emit no events.

**MUST NOT statements:**

- sc-cron MUST NOT include environment values in log events.
- The run log MUST NOT contain output lines returned by the hook.

### Rationale

Logging defaults to all; the app can set errors-only or off, and benchmarks run with off (phase-h PRD section 2, Cron output). The log receiver is the app's `sc_command::observability::SharedCanonicalLog`; this record is the one place the event content and levels are defined.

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
