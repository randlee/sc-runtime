# `sc-runtime-desktop` Requirements

**ID Range:** REQ-DSK-0001 to REQ-DSK-0002  
**Status:** Proposed  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

---

Requirements for the crate `sc-runtime-desktop` (directory `crates/sc-runtime-desktop`). Repo-level requirements are in [`../requirements.md`](../requirements.md). The crate holds the logic of the Tauri desktop shell so a generated desktop binary contains none. Source: PRD-UI-07 in [`../plans/phase-j/ui-presentations-prd.md`](../plans/phase-j/ui-presentations-prd.md). Every id is binding and is never reused.

## Purpose

The desktop window is a client of the daemon. `Bridge` attaches to a running daemon, or hosts one in the same process when none runs, forwards the one `call` command to the daemon's HTTP surface and stops a daemon it hosts when the window closes. The crate has no edge to `sc-runtime`: the application supplies the hosting closure.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-DSK-0001 to REQ-DSK-0002 | Requirements | - |

---

## REQ-DSK-0001: Desktop shell attaches to or hosts the daemon, forwards `call` and stops what it hosts

**Status:** Proposed  
**Version:** 1.1.3  

### Requirement Statement

**MUST statements:**

- `Bridge::attach_or_host` MUST host a daemon through the host closure only when no daemon answers at the endpoint.
- `Bridge::call` MUST return the envelope JSON that `POST /ops/<op>` returns for the same input.
- `Bridge::shutdown` MUST return only after the `run` of a daemon the bridge hosts has returned.
- Every failure the crate reports MUST be an `sc_command::OpError`.

### Rationale

One crate keeps the desktop shell free of operation logic, so desktop calls return the same envelope as the browser and the MCP App (PRD-UI-07, ANC-014, ANC-018). Hosting lets a user open the desktop alone, and attaching lets it share a daemon already running. Window close must free `daemon.lock` so the next start is not refused (PRD-UI-01). One error type, `OpError`, travels to the UI as an envelope. Known limit: a daemon that holds the lock but has not bound its endpoint yet gives the hosted daemon's own `RUNTIME.LOCK_HELD` error (REQ-DSK-0002).

### Success Criteria

**Acceptance Criteria:**

- [ ] An adapter test with a fixture daemon on a temporary root calls `attach_or_host`; the host closure, which owns a oneshot sender, is never called, and `call` reaches the fixture.
- [ ] An adapter test with no daemon at the endpoint hosts a daemon through the closure; `call("widget.echo", ...)` equals the envelope that the fixture's client gets from `POST /ops/widget.echo`; `shutdown` returns `Ok`, and a second fixture daemon starts on the same root.
- [ ] An adapter test whose host closure returns an error with no daemon answering gets, at top level, an `OpError` with the closure's own `code` (REQ-DSK-0002).
- [ ] An adapter test attaches to a fixture, stops it and asserts `call` returns a failure envelope with the code `DAEMON.NOT_RUNNING`.
- [ ] An adapter test calls `call` with an `op` containing `../health` and asserts `call` returns a failure envelope with the code `INPUT.INVALID` and the fixture receives no request.
- [ ] The ACL resolver test `sc_allow_call_capability_resolves_the_plugin_command` resolves the capability `sc:allow-call` to the command `plugin:sc|call`.
- [ ] The tests run with no window.

### Dependencies

**Requires:**

- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`
- the generated `crates/desktop` of a project with `ui = web-desktop`

### Implementation Notes

**Key Considerations:**

- `Bridge::attach_or_host` attaches when a daemon answers. `Bridge::call` builds its path with `sc_command::op_path(name: &str) -> Option<String>`, which returns `"/ops/" + name` when `name` satisfies the `OpName` charset (which excludes `/` and `%`) and `None` otherwise; `call` maps `None` to a failure envelope with the code `INPUT.INVALID` and sends no HTTP request. Path building lives with the UI-client contract in `sc-command` (Rand 18 Dec: "isn't this part of how ui clients are built?").
- The generated desktop app grants the Tauri capability `sc:allow-call`, which maps to the command `plugin:sc|call`.
- An unreachable daemon is returned by `call` as a failure envelope with the code `DAEMON.NOT_RUNNING`; a host closure whose future returns an `OpError`, with no daemon answering, returns that `OpError` unchanged; `DESKTOP.HOST_FAILED` covers only failures the bridge detects itself (REQ-DSK-0002).
- `Bridge::shutdown` cancels the token of a daemon the bridge hosts, and does nothing for an attached daemon.

### Test Strategy

**Test Types:**

- adapter tests on fixture daemons in a temporary instance root, with no window

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-07, decision D2)
- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (the host's `OpError` passed through unchanged, and the desktop failure codes `DESKTOP.HOST_FAILED`, `DESKTOP.HOST_PANICKED` and `DESKTOP.OUTCOME_UNKNOWN`)

---

## REQ-DSK-0002: Desktop shell passes through the host's error and reports bridge-detected failures and a timed-out `call` with their own codes

**Status:** Proposed  
**Version:** 1.2.0  

### Requirement Statement

**MUST statements:**

- When the host task panics, each `Bridge` method that waits for the host task to finish MUST return an `OpError` whose `ErrorKind` is `Internal` and whose `code` is `DESKTOP.HOST_PANICKED`.
- When the host closure's future returns an `OpError` and no daemon answers at the endpoint, `Bridge::attach_or_host` MUST return that same `OpError`, with the same `code`, as its top-level error.
- When the host closure's future returns `Ok` before the daemon binds the endpoint, `Bridge::attach_or_host` MUST return an `OpError` whose `code` is `DESKTOP.HOST_FAILED`.
- When the transport times out on a `Bridge::call` request, `Bridge::call` MUST return a failure envelope whose error has the kind `Unavailable`, the code `DESKTOP.OUTCOME_UNKNOWN` and a `suggested_action` telling the caller to verify the outcome before retrying.

### Rationale

A panicked host is a defect in the process, not an unavailable daemon, so it is reported as `Internal` with its own code rather than as `DESKTOP.HOST_FAILED`. A host that fails at startup reports its own typed code (for example `RUNTIME.LOCK_HELD` from the template's `StartupError`), with its own cause and recovery; returning that `OpError` unchanged at top level lets callers and tests act on the real cause instead of digging it out of a wrapper (wave-architect ruling, bead run-phase-j.10.22, finding .225, superseding run-phase-j.245). `DESKTOP.HOST_FAILED` is reserved for failures only the bridge can see: a host that ended `Ok` before binding, and a daemon that does not bind the endpoint before the bridge's startup deadline (the deadline case is kept in prose because the record is at its four-statement limit). A transport timeout does not tell the caller whether the daemon committed the request; reporting it as an internal failure invites a retry that can repeat a non-idempotent operation (finding run-phase-j.221, from closed run-phase-j.135). Other transport errors keep their stable `TRANSPORT.*` code.

### Success Criteria

**Acceptance Criteria:**

- [ ] A bridge test whose host closure panics after binding calls `shutdown` and gets an `OpError` with kind `Internal` and code `DESKTOP.HOST_PANICKED`.
- [ ] A bridge test whose host closure returns an `OpError` with code `RUNTIME.LOCK_HELD` and no daemon answering calls `attach_or_host` and gets a top-level `OpError` with code `RUNTIME.LOCK_HELD`, compared as a code, not a string prefix.
- [ ] A bridge test whose host closure returns `Ok` before binding calls `attach_or_host` and gets an `OpError` with code `DESKTOP.HOST_FAILED`.
- [ ] A bridge test whose host never binds, with the startup deadline driven by controlled inputs rather than sleeps, calls `attach_or_host` and gets an `OpError` with code `DESKTOP.HOST_FAILED`.
- [ ] A bridge test with a fixture daemon that does not answer before the transport timeout calls `call` and gets a failure envelope whose error has kind `Unavailable`, code `DESKTOP.OUTCOME_UNKNOWN` and a suggested action to verify the outcome before retrying; the test drives the timeout with controlled inputs, not sleeps.

### Dependencies

**Requires:**

- REQ-DSK-0001
- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `joined()` in `crates/sc-runtime-desktop/src/bridge.rs` maps a join error of the host task to `DESKTOP.HOST_PANICKED`; `Bridge::shutdown` and `Bridge::attach_or_host` both join through it.
- The host closure's future has the output `Result<(), sc_command::OpError>`; `Bridge::attach_or_host` returns the host's `OpError` as is; `host_failed` builds `DESKTOP.HOST_FAILED` only for the startup deadline and for a host that ended `Ok` before binding.
- The transport timeout of a `Bridge::call` request is `sc_transport::HANDLER_TIMEOUT` (public, 30 s), set through `Client::with_request_timeout`; the desktop crate keeps no private copy of the 30 s value.

### Test Strategy

**Test Types:**

- bridge tests on fixture daemons, with no window

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-07)
- [REQ-DSK-0001](#req-dsk-0001-desktop-shell-attaches-to-or-hosts-the-daemon-forwards-call-and-stops-what-it-hosts) (the desktop shell's attach, host, `call` and shutdown)
