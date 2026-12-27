## REQ-RT-0010: Open streams end when shutdown begins

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- When shutdown begins, `run` MUST end every open `/mcp` response stream by cancelling the cancellation token of the rmcp service mounted with `.mcp(...)`.
- When shutdown begins, `run` MUST end every open response body of a project route whose `content-type` is `text/event-stream`.

**MUST NOT statements:**

- When shutdown begins, `run` MUST NOT end a response body whose `content-type` is not `text/event-stream` before the drain bound of [REQ-RT-0027](../REQ-RT-0027/requirements.md).

### Rationale

An open `/mcp` stream or event-stream client holds the connection, so `run` waits the full 30-second drain; at drain expiry the held handler is answered `RUNTIME.DRAIN_TIMEOUT` and `run` returns `Ok(())` ([REQ-RT-0025](../REQ-RT-0025/requirements.md), [REQ-RT-0027](../REQ-RT-0027/requirements.md)), so the client loses its stream only after the full wait. A UI in a browser or chat host opens such streams. The rmcp service already ends its own streams from its token; only project event streams need the mapping. Amended 2026-12-27 (phase-m decision D54): drain expiry answers `RUNTIME.DRAIN_TIMEOUT` and `run` returns `Ok(())`, not `RUNTIME.SERVE_FAILED`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test mounts a project route returning an axum `Sse` that yields one event and then stays pending, reads the event from a client, cancels the shutdown token, and asserts `run` returns `Ok(())`.
- [ ] A test mounts an rmcp service with `.mcp(...)`, reads the first frame of a streaming `/mcp` response, cancels the shutdown token, and asserts `run` returns `Ok(())`.
- [ ] A core test passes a non-event-stream body through the stream-ending layer after the drain token is cancelled and asserts the body is unchanged.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0009](../REQ-RT-0009/requirements.md)
- [REQ-RT-0027](../REQ-RT-0027/requirements.md)
- [ADR-RT-0003](../../architecture.md)

---
