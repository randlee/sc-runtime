# `sc-runtime-desktop` Requirements

**ID Range:** REQ-DSK-0001 to REQ-DSK-0007
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

---

Requirements for the crate `sc-runtime-desktop` (directory `crates/sc-runtime-desktop`). Repo-level requirements are in [`../requirements.md`](../requirements.md). The crate holds the logic of the Tauri desktop shell so a generated desktop binary contains none. Source: PRD-UI-07 in [`../plans/phase-j/ui-presentations-prd.md`](../plans/phase-j/ui-presentations-prd.md). Every id is binding and is never reused. The file holds records of mixed status: each record's own **Status** governs it. REQ-DSK-0001 is Approved by the owner; REQ-DSK-0002 to REQ-DSK-0007 are Proposed.

## Purpose

The desktop window is a client of the daemon. `Bridge` attaches to a running daemon, or hosts one in the same process when none runs, forwards the one `call` command to the daemon's HTTP surface and stops a daemon it hosts when the window closes. The crate has no edge to `sc-runtime`: the application supplies the hosting closure.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-DSK-0001 to REQ-DSK-0007 | Requirements | - |

---

## REQ-DSK-0001: Desktop shell attaches to or hosts the daemon, forwards `call` and stops what it hosts

**Status:** Approved  
**Version:** 1.5.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-006): `sc-runtime-desktop`
reports failures as `sc_error::Error`, in place of `sc_command::OpError`; a
failure envelope carries its sc-error/1 document (REQ-CMD-0002).

**MUST statements:**

- `Bridge::attach_or_host` MUST host a daemon through the host closure only when no daemon answers at the endpoint.
- `Bridge::call` MUST return the envelope JSON that `POST /ops/<op>` returns for the same input.
- `Bridge::shutdown` MUST return only after the `run` of a daemon the bridge hosts has returned, or after it aborts the host task at `HOST_LIFECYCLE_TIMEOUT` (REQ-DSK-0006).
- Every failure the crate reports MUST be an `sc_error::Error`.

### Rationale

One crate keeps the desktop shell free of operation logic, so desktop calls return the same envelope as the browser and the MCP App (PRD-UI-07, ANC-014, ANC-018). Hosting lets a user open the desktop alone, and attaching lets it share a daemon already running. Window close must free `daemon.lock` so the next start is not refused (PRD-UI-01). One error type, `sc_error::Error`, travels to the UI as an envelope (formerly `OpError`). Known limit: a daemon that holds the lock but has not bound its endpoint yet gives the hosted daemon's own `RUNTIME.LOCK_HELD` error (REQ-DSK-0002). Version 1.3.0 amends the shutdown statement to admit the stop-deadline abort of REQ-DSK-0006; the amendment reflects the existing code and decision bead run-phase-j.283.6 (architect decision under the owner's delegation of in-phase decisions).

### Success Criteria

**Acceptance Criteria:**

- [x] An adapter test with a fixture daemon on a temporary root calls `attach_or_host`; the host closure, which owns a oneshot sender, is never called, and `call` reaches the fixture. (`attaches_to_a_running_daemon`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] An adapter test with no daemon at the endpoint hosts a daemon through the closure; `call("widget.echo", ...)` equals the envelope that the fixture's client gets from `POST /ops/widget.echo`; `shutdown` returns `Ok`, and a second fixture daemon starts on the same root. (`hosts_when_none_runs`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [ ] An adapter test whose host closure returns an error with no daemon answering gets, at top level, an `sc_error::Error` with the closure's own `code` (REQ-DSK-0002).
- [x] An adapter test attaches to a fixture, stops it and asserts `call` returns a failure envelope with the code `DAEMON.NOT_RUNNING`. (`daemon_gone_is_an_envelope`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] An adapter test calls `call` with an `op` containing `../health` and asserts `call` returns a failure envelope with the code `INPUT.INVALID` and the fixture receives no request. (`op_is_one_path_segment`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] The ACL resolver test `sc_allow_call_capability_resolves_the_plugin_command` resolves the capability `sc:allow-call` to the command `plugin:sc|call`. (`crates/sc-runtime-desktop/tests/permissions.rs`)
- [x] The tests run with no window. (`crates/sc-runtime-desktop/tests/bridge.rs` and `crates/sc-runtime-desktop/tests/permissions.rs` create no Tauri app or window)

### Dependencies

**Requires:**

- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`
- the generated `crates/desktop` of a project with `ui = web-desktop`

### Implementation Notes

**Key Considerations:**

- On a signal, the embedded daemon's cron work is cancelled after the drain, not before, so in-flight requests finish first (wave-architect ruling, hex-arch-1, 20 Dec 2026).
- `Bridge::attach_or_host` attaches when a daemon answers. `Bridge::call` builds its path with `sc_command::op_path(name: &str) -> Option<String>`, which returns `"/ops/" + name` when `name` satisfies the `OpName` charset (which excludes `/` and `%`) and `None` otherwise; `call` maps `None` to a failure envelope with the code `INPUT.INVALID` and sends no HTTP request. Path building lives with the UI-client contract in `sc-command` (Rand 18 Dec: "isn't this part of how ui clients are built?").
- The generated desktop app grants the Tauri capability `sc:allow-call`, which maps to the command `plugin:sc|call`.
- An unreachable daemon is returned by `call` as a failure envelope with the code `DAEMON.NOT_RUNNING`; a host closure whose future returns an `sc_error::Error`, with no daemon answering, returns that `sc_error::Error` unchanged; `DESKTOP.HOST_FAILED` covers only failures the bridge detects itself, a host panic included; a transport timeout on `call` is returned as a failure envelope with the code `DESKTOP.OUTCOME_UNKNOWN` with class `UNAVAILABLE` and a hint to verify the outcome before retrying (REQ-DSK-0002, ADR-CMD-0004).
- When the window closes, the plugin exits the process with status 1 if `Bridge::shutdown` fails and otherwise with the requested exit code (REQ-DSK-0003).
- The plugin's `call` command takes `tauri::State<Bridge>`; Tauri rejects the command when no `Bridge` is managed, so the crate defines no code of its own for a missing bridge (ruling R3-F5, bead run-phase-j.246.6).
- `Bridge::shutdown` cancels the token of a daemon the bridge hosts, and does nothing for an attached daemon.

### Test Strategy

**Test Types:**

- adapter tests on fixture daemons in a temporary instance root, with no window

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-07, decision D2)
- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (the host's `sc_error::Error` passed through unchanged, and the desktop failure codes `DESKTOP.HOST_FAILED` and `DESKTOP.OUTCOME_UNKNOWN`)
- [REQ-DSK-0003](#req-dsk-0003-desktop-plugin-exits-with-status-1-when-shutdown-fails) (the exit status after window close)
- [REQ-DSK-0005](#req-dsk-0005-sigterm-to-the-desktop-process-stops-the-hosted-daemon) (SIGTERM to the desktop process stops the hosted daemon; split from this record, which holds four MUST statements)
- [REQ-DSK-0007](#req-dsk-0007-sc-runtime-desktop-public-error-codes) (the public `codes` module that holds this record's codes, decision D86)

---

## REQ-DSK-0002: Desktop shell passes through the host's error and reports bridge-detected failures and a timed-out `call` with their own codes

**Status:** Proposed  
**Version:** 1.7.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003, ANC-006): the bridge returns `sc_error::Error` where it returned `OpError`; codes and messages are unchanged. `OpError`'s kind and `suggested_action` are gone, so the timed-out `call` reports the class `UNAVAILABLE` (REQ-CMD-0022) and a hint.

Amended 2026-12-27 (decision D86): the crate's public error-code API, the module `codes` and no root re-export of `DesktopError`, is stated in REQ-DSK-0007; this record's statements are unchanged.

**MUST statements:**

- When the host task panics, each `Bridge` method that waits for the host task to finish MUST return an `sc_error::Error` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` contains the panic text.
- When the host closure's future returns an `sc_error::Error` and no daemon answers at the endpoint, `Bridge::attach_or_host` MUST return that same `sc_error::Error`, with the same `code`, as its top-level error.
- When the host closure's future returns `Ok` before the daemon binds the endpoint, `Bridge::attach_or_host` MUST return an `sc_error::Error` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` is `host stopped before binding`.
- When the transport times out on a `Bridge::call` request, `Bridge::call` MUST return a failure envelope whose error has the class `UNAVAILABLE`, the code `DESKTOP.OUTCOME_UNKNOWN` and a hint telling the caller to verify the outcome before retrying.

### Rationale

A panicked host is a failure only the bridge can see, so it is reported as `DESKTOP.HOST_FAILED` with the panic text in its `message`; a separate panic code added a code without a different recovery (ruling R3-F2, bead run-phase-j.246.6). A host that fails at startup reports its own typed code (for example `RUNTIME.LOCK_HELD` from the template's `StartupError`), with its own cause and recovery; returning that `sc_error::Error` unchanged at top level lets callers and tests act on the real cause instead of digging it out of a wrapper (wave-architect ruling, bead run-phase-j.10.22, finding .225, superseding run-phase-j.245). `DESKTOP.HOST_FAILED` is reserved for failures only the bridge can see: a panicked host task, a host that ended `Ok` before binding, and a host task aborted at the stop deadline `HOST_LIFECYCLE_TIMEOUT` (REQ-DSK-0006). The `message` of `DESKTOP.HOST_FAILED` is the whole report (the join error text for a panic, `host stopped before binding`, or `host did not stop before deadline`). The bridge sets no startup deadline: the bind wait ends when the host signals the ready event (`on_bound`) or the host task ends, so a host that never binds and never exits keeps `attach_or_host` waiting; how a stuck startup is handled is an open owner decision on bead run-phase-j.258 (ruling R3-F4, bead run-phase-j.246.6). The stop deadline is REQ-DSK-0006. A transport timeout does not tell the caller whether the daemon committed the request; reporting it as an internal failure invites a retry that can repeat a non-idempotent operation (finding run-phase-j.221, from closed run-phase-j.135). Other transport errors keep their stable `TRANSPORT.*` code.

### Success Criteria

**Acceptance Criteria:**

- [x] A bridge test whose host closure panics after binding calls `shutdown` and gets an `sc_error::Error` with code `DESKTOP.HOST_FAILED` whose `message` contains the panic text. (`panic_after_binding_returns_host_failed_with_the_panic_cause`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A bridge test whose host closure returns an `sc_error::Error` with code `RUNTIME.LOCK_HELD` and no daemon answering calls `attach_or_host` and gets a top-level `sc_error::Error` with code `RUNTIME.LOCK_HELD`, compared as a code, not a string prefix. (`host_preserves_structured_startup_error`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A bridge test whose host closure returns `Ok` before binding calls `attach_or_host` and gets an `sc_error::Error` with code `DESKTOP.HOST_FAILED` and `message` `host stopped before binding`. (`before_binding_success_and_panic_are_errors`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A unit test gives the bridge's transport-error mapping a transport error with the timed-out code and gets an error with class `UNAVAILABLE`, code `DESKTOP.OUTCOME_UNKNOWN` and a hint to verify the outcome before retrying. The test uses no clock. (`transport_timeouts_report_unknown_outcome_and_verify_before_retry`, `crates/sc-runtime-desktop/src/bridge.rs`)

### Dependencies

**Requires:**

- REQ-DSK-0001
- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `joined()` in `crates/sc-runtime-desktop/src/bridge.rs` and `host_result()` map a panic (join error) of the host task to `DESKTOP.HOST_FAILED` through `host_failed(message)`, with the join error text, which holds the panic text, as the `message`; `Bridge::shutdown` and `Bridge::attach_or_host` both join through it.
- The host closure's future has the output `Result<(), sc_error::Error>`; `Bridge::attach_or_host` returns the host's `sc_error::Error` as is; `host_failed` builds `DESKTOP.HOST_FAILED` only for a panicked host task, a host that ended `Ok` before binding and a host task aborted at `HOST_LIFECYCLE_TIMEOUT` (REQ-DSK-0006); the bind wait has no startup deadline (bead run-phase-j.258).
- The transport timeout of a `Bridge::call` request is `sc_transport::HANDLER_TIMEOUT` plus the private desktop constant `DAEMON_RESPONSE_MARGIN`, set through `Client::with_request_timeout`, so the daemon's own `RUNTIME.REQUEST_TIMEOUT` and `RUNTIME.DRAIN_TIMEOUT` envelopes reach the UI and `DESKTOP.OUTCOME_UNKNOWN` applies only when that client timeout expires (REQ-DSK-0004).
- The `/health` attach probe of `Bridge::attach_or_host` uses a separate transport client built with `Client::new`, which keeps the short default timeout (2 s), not the `Bridge::call` request client.

### Test Strategy

**Test Types:**

- bridge tests on fixture daemons, with no window

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-07)
- [REQ-DSK-0001](#req-dsk-0001-desktop-shell-attaches-to-or-hosts-the-daemon-forwards-call-and-stops-what-it-hosts) (the desktop shell's attach, host, `call` and shutdown)
- [REQ-DSK-0006](#req-dsk-0006-desktop-shell-aborts-a-host-task-that-misses-the-stop-deadline) (the stop-deadline abort, the third `DESKTOP.HOST_FAILED` case; split from this record, which holds four MUST statements)

---

## REQ-DSK-0003: Desktop plugin exits with status 1 when shutdown fails

**Status:** Proposed  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- When `Bridge::shutdown` returns an error after an exit request, the `sc` plugin MUST exit the process with status 1.
- When `Bridge::shutdown` returns `Ok` after an exit request, the `sc` plugin MUST exit the process with the exit code the exit request carries.

### Rationale

The plugin prevents the first exit so a hosted daemon is cancelled and joined before the process ends (REQ-DSK-0001). A failed shutdown has no window left to show an error, so exit status 1 is the plugin's whole report of it; a successful shutdown must not change the code the application asked for (finding run-phase-j.208).

### Success Criteria

**Acceptance Criteria:**

- [x] A unit test gives a failed shutdown with requested code 7 and gets exit code 1, and a successful shutdown with requested code 7 and gets 7. (`shutdown_failure_overrides_exit_code_and_success_preserves_it`, `crates/sc-runtime-desktop/src/plugin.rs`)

### Dependencies

**Requires:**

- REQ-DSK-0001

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `requested_exit_code` in `crates/sc-runtime-desktop/src/plugin.rs` returns 1 when shutdown failed and otherwise the requested code, or 0 when the exit request carries none; the `RunEvent::ExitRequested` handler of `plugin()` passes its result to `AppHandle::exit` after `Bridge::shutdown` returns.

### Test Strategy

**Test Types:**

- unit tests of the exit-code decision, with no window

### Related Documents

**Design Documents:**

- [REQ-DSK-0001](#req-dsk-0001-desktop-shell-attaches-to-or-hosts-the-daemon-forwards-call-and-stops-what-it-hosts) (the desktop shell's shutdown)

---

## REQ-DSK-0004: Desktop request timeout exceeds the daemon handler deadline

**Status:** Proposed  
**Version:** 1.0.1  

### Requirement Statement

**MUST statements:**

- The transport timeout of a `Bridge::call` request MUST be greater than `sc_transport::HANDLER_TIMEOUT`.

### Rationale

The daemon ends a handler at `HANDLER_TIMEOUT` with its own `RUNTIME.REQUEST_TIMEOUT` envelope, and a draining daemon answers with `RUNTIME.DRAIN_TIMEOUT`. A client timeout equal to the handler deadline can expire first and hide those envelopes behind `DESKTOP.OUTCOME_UNKNOWN`, which tells the user less. A client timeout above the handler deadline lets the daemon's envelope reach the UI, so `DESKTOP.OUTCOME_UNKNOWN` (REQ-DSK-0002) means only that the daemon did not answer (finding run-phase-j.249, bead run-phase-j.246.6).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test asserts that the desktop request timeout is greater than `sc_transport::HANDLER_TIMEOUT`.
- [ ] A bridge test with a controlled server that answers at once with a `RUNTIME.REQUEST_TIMEOUT` failure envelope (status and body as the daemon sends them) calls `Bridge::call` and gets that code unchanged, not `DESKTOP.OUTCOME_UNKNOWN`. The test uses no clock.

### Dependencies

**Requires:**

- REQ-DSK-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- The request timeout is `sc_transport::HANDLER_TIMEOUT` plus `DAEMON_RESPONSE_MARGIN`, a private constant of `sc-runtime-desktop`, so the crate adds no public item and no edge to `sc-runtime`. The margin covers sc-runtime's `DRAIN_BACKSTOP` (`crates/sc-runtime/src/constants.rs`), the time after the drain for connections to close once handlers return (wave-architect ruling, hex-arch-1).
- The `/health` attach probe keeps the default `Client::new` timeout (REQ-DSK-0002).

### Test Strategy

**Test Types:**

- a unit test of the timeout value and a bridge test against a controlled server, with no clock and no window. sc-runtime's own tests cover the daemon sending `RUNTIME.REQUEST_TIMEOUT` at its deadline (wave-architect ruling, bead run-phase-j.246.6).

### Related Documents

**Design Documents:**

- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (`DESKTOP.OUTCOME_UNKNOWN` on a timed-out `call`)

---

## REQ-DSK-0005: SIGTERM to the desktop process stops the hosted daemon

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

**MUST statements:**

- When the desktop process receives SIGTERM, the `run` of the hosted daemon MUST start the shutdown sequence.
- After the `run` of the hosted daemon has returned on SIGTERM, `Bridge::call` MUST return a failure envelope with the code `DAEMON.NOT_RUNNING`.

### Rationale

A daemon hosted in the desktop process keeps the process signal handling of every daemon (REQ-RT-0005), so the crate adds no public item to turn it off (owner decision, 2026-12-20). SIGTERM therefore stops only the hosted daemon; the window stays open, and a later call reports the daemon as down in the same envelope as an unreachable daemon (REQ-DSK-0001). This record holds the signal behaviour split from REQ-DSK-0001, which holds four MUST statements.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `#[cfg(unix)]` test starts a desktop process in a child process with no daemon at the endpoint, so the bridge hosts one, sends SIGTERM to the child and asserts the hosted daemon's `run` returns `Ok(())` after the shutdown sequence.
- [ ] In the same scenario, a `Bridge::call` made after that `run` has returned gets a failure envelope with the code `DAEMON.NOT_RUNNING`.

### Dependencies

**Requires:**

- REQ-DSK-0001
- REQ-RT-0005

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`
- the generated `crates/desktop` of a project with `ui = web-desktop`

### Implementation Notes

**Key Considerations:**

- The hosted daemon is built with the production run control, which installs the SIGINT and SIGTERM listeners; only tests turn them off.

### Test Strategy

**Test Types:**

- child-process tests on an isolated machine, never on a developer's host ([NFR-RUN-0010](../requirements.md))

### Related Documents

**Design Documents:**

- [REQ-DSK-0001](#req-dsk-0001-desktop-shell-attaches-to-or-hosts-the-daemon-forwards-call-and-stops-what-it-hosts) (hosting, `call`, and `DAEMON.NOT_RUNNING` for an unreachable daemon)
- [REQ-RT-0005](../sc-runtime/staging/REQ-RT-0005/requirements.md) (the signals that start the shutdown sequence)

---

## REQ-DSK-0006: Desktop shell aborts a host task that misses the stop deadline

**Status:** Proposed  
**Version:** 1.1.0
**Created:** 2026-12-20  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003): the stop-deadline error
is an `sc_error::Error` in place of an `OpError`.

**MUST statements:**

- When the host task has not finished within `HOST_LIFECYCLE_TIMEOUT` of a `Bridge` method starting to wait for it, that method MUST abort the host task before it returns.
- When a `Bridge` method aborts the host task at `HOST_LIFECYCLE_TIMEOUT`, that method MUST return an `sc_error::Error` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` is `host did not stop before deadline`.

### Rationale

A host that ignores its cancellation token would otherwise keep `Bridge::shutdown`, and the window close that waits on it, from ever returning. The abort is a failure only the bridge can see, so it is the third `DESKTOP.HOST_FAILED` case beside a panicked host and a host that ended `Ok` before binding (REQ-DSK-0002; finding run-phase-j.289, bead run-phase-j.283.6, wave architect hex-arch-1). `HOST_LIFECYCLE_TIMEOUT` exceeds sc-runtime's drain window so a daemon that drains normally finishes its cleanup before the abort. This record holds the stop-deadline behaviour split from REQ-DSK-0002, which holds four MUST statements.

### Success Criteria

**Acceptance Criteria:**

- [x] A unit test on a paused clock joins a host task that ignores cancellation and gets an `sc_error::Error` with code `DESKTOP.HOST_FAILED`, and the host task is dropped before the join returns. (`shutdown_deadline_aborts_a_host_that_ignores_cancel`, `crates/sc-runtime-desktop/src/bridge.rs`)
- [ ] A test asserts that the `message` of the stop-deadline error is `host did not stop before deadline`.

### Dependencies

**Requires:**

- REQ-DSK-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `joined()` in `crates/sc-runtime-desktop/src/bridge.rs` waits for the host task under `tokio::time::timeout(HOST_LIFECYCLE_TIMEOUT, ...)`; on expiry it calls `abort()`, awaits the aborted task and returns `host_failed("host did not stop before deadline")`. `Bridge::shutdown` and the `Bridge::attach_or_host` paths that stop a started host join through it.
- `HOST_LIFECYCLE_TIMEOUT` is a private constant of `sc-runtime-desktop`, chosen above sc-runtime's 30 s drain (`full_daemon_drain_finishes_before_host_stop_deadline`).

### Test Strategy

**Test Types:**

- unit tests on a paused Tokio clock, with no window

### Related Documents

**Design Documents:**

- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (the other `DESKTOP.HOST_FAILED` cases)

---

## REQ-DSK-0007: sc-runtime-desktop public error codes

**Status:** Proposed
**Version:** 1.0.0
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- The crate `sc-runtime-desktop` MUST expose a public module `codes`, generated by `sc_error::error_codes!`, that holds the code constants for `DESKTOP.HOST_FAILED`, `DESKTOP.OUTCOME_UNKNOWN` and the class `UNAVAILABLE`.

**MUST NOT statements:**

- The crate root of `sc-runtime-desktop` MUST NOT re-export `DesktopError`.

### Rationale

A consumer that receives an `sc_error::Error` from the bridge (REQ-DSK-0002) tests its code with `Error::is` against a code constant; the constants must therefore be public, under `sc_runtime_desktop::codes`, as for other crates (decision D83 item 3). The root re-export `pub use codes::DesktopError` has no consumer and duplicates the module path, so it is dropped (decision D86).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test outside the crate imports `sc_runtime_desktop::codes`, takes an `sc_error::Error` with code `DESKTOP.HOST_FAILED` from the bridge and checks it with `Error::is` against the `codes` constant for `DESKTOP.HOST_FAILED`.
- [ ] The same test checks `DESKTOP.OUTCOME_UNKNOWN` and the class `UNAVAILABLE` through constants of `sc_runtime_desktop::codes`.
- [ ] A search of `crates/sc-runtime-desktop/src/lib.rs` finds no `pub use` that re-exports `DesktopError`.

### Dependencies

**Requires:**

- REQ-DSK-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Related Documents

**Design Documents:**

- [decisions.md](../plans/phase-m/decisions.md) (D86)
- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (the errors whose codes this module holds)
