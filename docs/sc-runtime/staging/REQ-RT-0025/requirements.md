## REQ-RT-0025: Instance-lock release and return value of graceful shutdown

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- `run` MUST finish the connection drain of [REQ-RT-0023](../REQ-RT-0023/requirements.md) before it stops serving on the listener.
- `run` MUST release the instance lock after it releases the endpoint lock and before it returns.
- After the shutdown sequence completes, `run` MUST return `Ok(())`.

**MUST NOT statements:**

- `run` MUST NOT delete the file `daemon.lock` in the instance root.

### Rationale

Amended 2026-12-27 (phase-m, ANC-002).

Steps 1 to 5 of the shutdown sequence happen in order: drain, stop serving, endpoint cleanup ([REQ-RT-0024](../REQ-RT-0024/requirements.md)), application cleanup ([REQ-RT-0026](../REQ-RT-0026/requirements.md)), then instance-lock release. Releasing the lock is enough for the next start; deleting the file would let a second daemon lock a new file while the first still holds the old one. `Ok(())` follows from the `Result<(), sc_error::Error>` return type in [REQ-RT-0007](../REQ-RT-0007/requirements.md).

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated machine, never on a developer's host ([NFR-RUN-0010](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] After the child of the [REQ-RT-0023](../REQ-RT-0023/requirements.md) scenario exits, a new daemon on the same instance root starts successfully, proving the lock was released, and `daemon.lock` still exists.
- [ ] A test asserts `run()` returns `Ok(())` after a signal-initiated shutdown (the child's exit code is the success code).
- [ ] A test records the order of drain end, listener stop, socket removal, endpoint-lock release and instance-lock release and asserts that order.

### Dependencies

**Related:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md)
- [REQ-RT-0023](../REQ-RT-0023/requirements.md)
- [REQ-RT-0024](../REQ-RT-0024/requirements.md)
- [REQ-RT-0026](../REQ-RT-0026/requirements.md)

---
