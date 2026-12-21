## REQ-RT-0036: Instance-lock contention returns `LockHeld` without waiting

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

The instance lock is the lock of [REQ-RT-0002](../REQ-RT-0002/requirements.md).
The attempt is a non-blocking try-lock (decided in this document; the design
states the exclusive lock but not whether the attempt waits).

**MUST statements:**

- When another process holds the instance lock, `run` MUST return a `RuntimeError` whose `kind()` is `LockHeld`.

**MUST NOT statements:**

- `run` MUST NOT wait for another process to release the instance lock.
- When another process holds the instance lock, `run` MUST NOT call the stores closure.
- When another process holds the instance lock, `run` MUST NOT bind a listener.

### Rationale

A second daemon that waited would hang its caller, and one that opened the
stores or bound a listener would be a second writer or a second endpoint.
`LockHeld` is listed in [REQ-RT-0007](../REQ-RT-0007/requirements.md).

Version 1.0.0 is divided from [REQ-RT-0002](../REQ-RT-0002/requirements.md)
version 1.0.0, which held these obligations.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test starts one daemon on a tempdir instance root, then calls `run()` for a second daemon on the same instance root, and asserts the second returns the `RuntimeErrorKind::LockHeld` kind within the test timeout while the first daemon is still running.
- [ ] The same test asserts the second daemon's stores closure was never called (a flag set by the closure stays unset) and that no second listener was bound.

### Dependencies

**Related:**

- [REQ-RT-0002](../REQ-RT-0002/requirements.md)
- [REQ-RT-0007](../REQ-RT-0007/requirements.md)

---
