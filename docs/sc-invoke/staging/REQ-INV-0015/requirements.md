# Requirement: Session termination and reaping

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0015: Session termination and reaping

**Status:** Proposed

### Requirement Statement

**MUST statements:**
- The `Session` supervisor MUST select its next event from cancellation, child exit, and the drop-notify channel without polling.
- On cancellation or drop of a `Session`, its termination path MUST kill its Unix process group or Windows job object, including when drop occurs without an async runtime.
- After that kill step, the `Session` termination path MUST reap its child within 5 seconds, using a bounded blocking wait when drop occurs without an async runtime.

**MUST NOT statements:**

- A `Session` MUST NOT terminate its child because of an implicit deadline.

### Rationale

Long-lived sessions end through explicit cancellation, child exit, or ownership release. An event-driven supervisor owns the process-tree cleanup so releasing the handle does not leave a running child behind. This record concerns the concrete Session API; REQ-INV-0007 governs one-shot invocation.

### Success Criteria

- Drive cancellation and drop separately with a child blocked on stdin; confirm termination and reaping on Unix and Windows without sleeps or races.
- Drive supervisor events with controlled inputs and confirm the child-exit path completes without polling.
- Exercise drop outside an async runtime: start_kill initiates termination and the bounded blocking wait reaps the child within the 5-second grace.
- Advance a controlled clock while a session awaits input; no implicit deadline ends the child.
