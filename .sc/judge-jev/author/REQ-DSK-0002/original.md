## REQ-DSK-0002: Desktop shell passes through the host's error and reports bridge-detected failures and a timed-out `call` with their own codes

**Status:** Proposed  
**Version:** 1.6.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-006): the bridge returns `sc_error::Error` where it returned `OpError`; codes and messages are unchanged.

**MUST statements:**

- When the host task panics, each `Bridge` method that waits for the host task to finish MUST return an `sc_error::Error` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` contains the panic text.
- When the host closure's future returns an `sc_error::Error` and no daemon answers at the endpoint, `Bridge::attach_or_host` MUST return that same `sc_error::Error`, with the same `code`, as its top-level error.
- When the host closure's future returns `Ok` before the daemon binds the endpoint, `Bridge::attach_or_host` MUST return an `sc_error::Error` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` is `host stopped before binding`.
- When the transport times out on a `Bridge::call` request, `Bridge::call` MUST return a failure envelope whose error has the kind `Unavailable`, the code `DESKTOP.OUTCOME_UNKNOWN` and a `suggested_action` telling the caller to verify the outcome before retrying.

### Rationale

A panicked host is a failure only the bridge can see, so it is reported as `DESKTOP.HOST_FAILED` with the panic text in its `message`; a separate panic code added a code without a different recovery (ruling R3-F2, bead run-phase-j.246.6). A host that fails at startup reports its own typed code (for example `RUNTIME.LOCK_HELD` from the template's `StartupError`), with its own cause and recovery; returning that `sc_error::Error` unchanged at top level lets callers and tests act on the real cause instead of digging it out of a wrapper (wave-architect ruling, bead run-phase-j.10.22, finding .225, superseding run-phase-j.245). `DESKTOP.HOST_FAILED` is reserved for failures only the bridge can see: a panicked host task, a host that ended `Ok` before binding, and a host task aborted at the stop deadline `HOST_LIFECYCLE_TIMEOUT` (REQ-DSK-0006). `DESKTOP.HOST_FAILED` carries no `details` and so no `cause`: its `message` is the whole report (the join error text for a panic, `host stopped before binding`, or `host did not stop before deadline`). The bridge sets no startup deadline: the bind wait ends when the host signals the ready event (`on_bound`) or the host task ends, so a host that never binds and never exits keeps `attach_or_host` waiting; how a stuck startup is handled is an open owner decision on bead run-phase-j.258 (ruling R3-F4, bead run-phase-j.246.6). The stop deadline is REQ-DSK-0006. A transport timeout does not tell the caller whether the daemon committed the request; reporting it as an internal failure invites a retry that can repeat a non-idempotent operation (finding run-phase-j.221, from closed run-phase-j.135). Other transport errors keep their stable `TRANSPORT.*` code.

### Success Criteria

**Acceptance Criteria:**

- [x] A bridge test whose host closure panics after binding calls `shutdown` and gets an `sc_error::Error` with code `DESKTOP.HOST_FAILED` whose `message` contains the panic text. (`panic_after_binding_returns_host_failed_with_the_panic_cause`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A bridge test whose host closure returns an `sc_error::Error` with code `RUNTIME.LOCK_HELD` and no daemon answering calls `attach_or_host` and gets a top-level `sc_error::Error` with code `RUNTIME.LOCK_HELD`, compared as a code, not a string prefix. (`host_preserves_structured_startup_error`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A bridge test whose host closure returns `Ok` before binding calls `attach_or_host` and gets an `sc_error::Error` with code `DESKTOP.HOST_FAILED` and `message` `host stopped before binding`. (`before_binding_success_and_panic_are_errors`, `crates/sc-runtime-desktop/tests/bridge.rs`)
- [x] A unit test gives the bridge's transport-error mapping a transport error with the timed-out code and gets an error with kind `Unavailable`, code `DESKTOP.OUTCOME_UNKNOWN` and a suggested action to verify the outcome before retrying. The test uses no clock. (`transport_timeouts_report_unknown_outcome_and_verify_before_retry`, `crates/sc-runtime-desktop/src/bridge.rs`)

### Dependencies

**Requires:**

- REQ-DSK-0001
- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `joined()` in `crates/sc-runtime-desktop/src/bridge.rs` and `host_result()` map a panic (join error) of the host task to `DESKTOP.HOST_FAILED` through `host_failed(message)`, with the join error text, which holds the panic text, as the `message` and no `details`; `Bridge::shutdown` and `Bridge::attach_or_host` both join through it.
- The host closure's future has the output `Result<(), sc_command::OpError>`; `Bridge::attach_or_host` returns the host's `sc_error::Error` as is; `host_failed` builds `DESKTOP.HOST_FAILED` only for a panicked host task, a host that ended `Ok` before binding and a host task aborted at `HOST_LIFECYCLE_TIMEOUT` (REQ-DSK-0006); the bind wait has no startup deadline (bead run-phase-j.258).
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

