## REQ-RT-0017: `run` stops at a failed start-up step

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

A failed start-up step is returned as an `Err` holding an `sc_error::Error`, as every failure of `run` is ([REQ-RT-0032](../REQ-RT-0032/requirements.md)).

**MUST NOT statements:**

- If a start-up step fails, `run` MUST NOT execute any later start-up step.

### Rationale

Amended 2026-12-27 (phase-m, ANC-002).

A daemon that cannot take its lock, open its stores or bind must not continue into a half-started state; the caller gets one error ([REQ-RT-0016](../REQ-RT-0016/requirements.md) lists the steps).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test holds the lock on the instance root, calls `run()`, and asserts it returns `Err`, and that the stores, routes and MCP closures were never called and no listener was bound.
- [ ] A test whose stores closure returns an error asserts `run()` returns `Err`, and that the routes and MCP closures were never called and no listener was bound (connecting to the endpoint fails).
- [ ] A test that makes the bind fail (the TCP port is already in use) asserts `run()` returns `Err` after the stores closure ran, and that no request was served.

---
