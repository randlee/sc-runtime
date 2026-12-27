## REQ-RT-0024: Endpoint and socket-file cleanup during graceful shutdown

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- After the connection drain ([REQ-RT-0023](../REQ-RT-0023/requirements.md)), `run` MUST stop serving on the listener before it removes the socket file.
- When the endpoint is a Unix domain socket, `run` MUST remove the socket file before it releases the endpoint lock.
- `run` MUST release the endpoint lock before it returns.

**MUST NOT statements:**

- `run` MUST NOT delete the endpoint-lock file.

### Rationale

A socket file left behind trips the next start or a client. Removing it while the endpoint lock is still held means no other daemon can bind the same path between removal and release (ADR-TRN-0006 in [`docs/sc-transport/architecture.md`](../../../sc-transport/architecture.md)). The endpoint-lock file stays, because deleting it would let two daemons lock different files for one endpoint. This is steps 3 and 4 of the shutdown sequence.

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated machine, never on a developer's host ([NFR-RUN-0010](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] After the SIGTERM scenario of [REQ-RT-0023](../REQ-RT-0023/requirements.md), the test asserts the socket file no longer exists and the endpoint-lock file still exists.
- [ ] After the child exits, a new daemon on the same endpoint starts successfully, proving the endpoint lock was released.

### Dependencies

**Related:**

- [REQ-RT-0023](../REQ-RT-0023/requirements.md)
- [REQ-RT-0025](../REQ-RT-0025/requirements.md)

---
