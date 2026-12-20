# `sc-runtime-desktop` Requirements

**ID Range:** REQ-DSK-0001  
**Status:** Proposed  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

Requirements for the crate `sc-runtime-desktop` (directory `crates/sc-runtime-desktop`). Repo-level requirements are in [`../requirements.md`](../requirements.md). The crate holds the logic of the Tauri desktop shell so a generated desktop binary contains none. Source: PRD-UI-07 in [`../plans/phase-j/ui-presentations-prd.md`](../plans/phase-j/ui-presentations-prd.md). Every id is binding and is never reused.

## Purpose

The desktop window is a client of the daemon. `Bridge` attaches to a running daemon, or hosts one in the same process when none runs, forwards the one `call` command to the daemon's HTTP surface and stops a daemon it hosts when the window closes. The crate has no edge to `sc-runtime`: the application supplies the hosting closure.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-DSK-0001 | Requirements | - |

---

## REQ-DSK-0001: Desktop shell attaches to or hosts the daemon, forwards `call` and stops what it hosts

**Status:** Proposed  
**Version:** 1.1.0  

### Requirement Statement

**MUST statements:**

- `Bridge::attach_or_host` MUST host a daemon through the host closure only when no daemon answers at the endpoint.
- `Bridge::call` MUST return the envelope JSON that `POST /ops/<op>` returns for the same input.
- `Bridge::shutdown` MUST return only after the `run` of a daemon the bridge hosts has returned.
- Every failure the crate reports MUST be an `sc_command::OpError`.

### Rationale

One crate keeps the desktop shell free of operation logic, so desktop calls return the same envelope as the browser and the MCP App (PRD-UI-07, ANC-014, ANC-018). Hosting lets a user open the desktop alone, and attaching lets it share a daemon already running. Window close must free `daemon.lock` so the next start is not refused (PRD-UI-01). One error type, `OpError`, travels to the UI as an envelope. Known limit: a daemon that holds the lock but has not bound its endpoint yet gives `DESKTOP.HOST_FAILED`.

### Success Criteria

**Acceptance Criteria:**

- [ ] An adapter test with a fixture daemon on a temporary root calls `attach_or_host`; the host closure, which owns a oneshot sender, is never called, and `call` reaches the fixture.
- [ ] An adapter test with no daemon at the endpoint hosts a daemon through the closure; `call("widget.echo", ...)` equals the envelope that the fixture's client gets from `POST /ops/widget.echo`; `shutdown` returns `Ok`, and a second fixture daemon starts on the same root.
- [ ] An adapter test whose host closure returns an error with no daemon answering gets `DESKTOP.HOST_FAILED` carrying the closure's message.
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
- An unreachable daemon is returned by `call` as a failure envelope with the code `DAEMON.NOT_RUNNING`; a host closure that fails before its daemon binds, with no daemon answering, is `DESKTOP.HOST_FAILED`.
- `Bridge::shutdown` cancels the token of a daemon the bridge hosts, and does nothing for an attached daemon.

### Test Strategy

**Test Types:**

- adapter tests on fixture daemons in a temporary instance root, with no window

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-07, decision D2)
