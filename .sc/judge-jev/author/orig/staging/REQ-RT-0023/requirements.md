## REQ-RT-0023: Connection drain during graceful shutdown

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- After shutdown begins, `run` MUST refuse every new connection attempt.
- After shutdown begins, `run` MUST let each request already in flight run to completion and send its response, until the drain bound ([REQ-RT-0027](../REQ-RT-0027/requirements.md)) expires, except a response stream that [REQ-RT-0010](../REQ-RT-0010/requirements.md) ends when shutdown begins.

### Rationale

A restart must not drop a request that was already accepted. Refusing new connections first makes the set of requests to finish fixed. This is steps 1 and 2 of the shutdown sequence started by [REQ-RT-0005](../REQ-RT-0005/requirements.md) or [REQ-RT-0009](../REQ-RT-0009/requirements.md).

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated machine, never on a developer's host ([NFR-RUN-0010](../../../requirements.md)).

**Acceptance Criteria:**

- [ ] A `#[cfg(unix)]` test starts a daemon in a child process with a route that blocks on a signal the test controls, sends a request, sends SIGTERM while the request is in flight, then releases the handler and asserts the client receives the complete successful response.
- [ ] The same test asserts that a new connection attempt after the signal fails.
- [ ] The same scenario with SIGINT passes the same assertions.

### Dependencies

**Related:**

- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0027](../REQ-RT-0027/requirements.md)
- [REQ-RT-0010](../REQ-RT-0010/requirements.md)

---
