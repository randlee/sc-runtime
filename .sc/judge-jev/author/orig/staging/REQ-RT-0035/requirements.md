## REQ-RT-0035: How long `run` holds the instance lock

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

The instance lock is the lock of [REQ-RT-0002](../REQ-RT-0002/requirements.md).
Taking the lock before the stores closure and before any listener is bound is
owned by [REQ-RT-0016](../REQ-RT-0016/requirements.md) (start-up order,
statements 2 and 3). Holding it
until the cleanup callback of `run_with_cleanup` finishes, on success and on
startup errors, with successful stores and the runtime logger still owned, is
owned by [REQ-RT-0026](../REQ-RT-0026/requirements.md).

**MUST statements:**

- `run` MUST hold the instance lock until the process exits or `run` returns.

### Rationale

The lock comes before the stores so a second daemon never opens the local
database, and before the listener so a second daemon never accepts a request.
Holding it to the end, and through application cleanup, keeps a new daemon
from starting while this one still owns its stores.

Version 1.0.0 is divided from [REQ-RT-0002](../REQ-RT-0002/requirements.md)
version 1.0.0, which held these obligations. Its obligations on the lock
before the stores closure, before the listener and through cleanup were left with REQ-RT-0016 and
REQ-RT-0026, which own them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test runs a daemon, stops it, and asserts another process could not lock `daemon.lock` until `run()` returned.

### Dependencies

**Related:**

- [REQ-RT-0002](../REQ-RT-0002/requirements.md)
- [REQ-RT-0016](../REQ-RT-0016/requirements.md)
- [REQ-RT-0026](../REQ-RT-0026/requirements.md)

---
