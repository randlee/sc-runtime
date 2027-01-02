# Requirement: Session termination and reaping

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-INV-0015: Session termination and reaping

**Status:** Proposed

### Requirement Statement

**MUST statements:**
- The `Session` supervisor MUST select its next event from cancellation, an explicit `Session::terminate` call, child exit, and the drop-notify channel without polling.
- On cancellation or drop of a `Session`, its termination path MUST kill its Unix process group or Windows job object, including when drop occurs without an async runtime.
- After that kill step, the `Session` termination path MUST reap its child within 5 seconds, using a bounded blocking wait when drop occurs without an async runtime.

**MUST NOT statements:**

- A `Session` MUST NOT terminate its child because of an implicit deadline.

### Rationale

Long-lived sessions end through explicit cancellation, an explicit `Session::terminate` call, child exit, or ownership release. `Session::terminate` sends SIGTERM to the session's process group on Unix, or CTRL_BREAK_EVENT to it on Windows, and never a hard kill; the session then ends the way it does on child exit. An event-driven supervisor owns the process-tree cleanup so releasing the handle does not leave a running child behind. This record concerns the concrete Session API; REQ-INV-0007 governs one-shot invocation.

### Success Criteria

- Drive cancellation and drop separately with a child blocked on stdin; confirm termination and reaping on Unix and Windows without sleeps or races.
- Drive supervisor events with controlled inputs and confirm the child-exit path completes without polling.
- Exercise drop outside an async runtime: start_kill initiates termination and the bounded blocking wait reaps the child within the 5-second grace.
- Advance a controlled clock while a session awaits input; no implicit deadline ends the child.
- Call `Session::terminate` on a session whose child traps SIGTERM, writes a marker and exits; confirm the session reads the marker to end of file.

### Related Documents

- Amendment 0.2.0 (2027-01-01): added `Session::terminate` as a session end path, per phase-o decisions D22 and D27 (REQ-AI-0038 allows only SIGINT/SIGTERM to stop claude).
