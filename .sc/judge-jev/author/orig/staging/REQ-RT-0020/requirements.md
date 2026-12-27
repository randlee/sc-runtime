# Requirement: One router assembled in step 4 and served on every listener

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0020: One router assembled in step 4 and served on every listener

**Status:** Active  

### Requirement Statement

The router built in step 4 merges: the project's routes from the `OpenApiRouter` ([REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021)); `GET /openapi.json` ([REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021)); `GET /health` and `GET /metrics` ([REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)); and, only if `.mcp(...)` was called, the rmcp service at `/mcp` ([REQ-RT-0022](../REQ-RT-0022/requirements.md#req-rt-0022)). The start-up order around step 4 is [REQ-RT-0016](../REQ-RT-0016/requirements.md#req-rt-0016).

**MUST statements:**

- In step 4 of `run`, after the stores closure returns and before any listener is bound, `sc-runtime` MUST build exactly one router.
- `run` MUST serve that one router unchanged on every listener it binds.
- `sc-runtime` MUST mount the project's `OpenApiRouter` without wrapping it in a type of its own.

**MUST NOT statements:**

- `sc-runtime` MUST NOT serve MCP on any listener other than the one listener that serves the router.

### Rationale

One router on one listener means a project deploys and secures one endpoint, and MCP is reachable only as `/mcp` on it; a separate MCP port or process would need a listener of its own, which the MUST NOT statement excludes. Mounting the rmcp service as given is REQ-RT-0022. v0.1 binds one listener ([REQ-RT-0001](../REQ-RT-0001/requirements.md#req-rt-0001)). Mounting what the project gives keeps `sc-runtime` from owning the project's types. Split from [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004); the shape is [ADR-RUN-0202](../../../architecture.md#adr-run-0202).

### Success Criteria

**Acceptance Criteria:**

- [ ] One `DaemonFixture` test calls a project route, `GET /openapi.json`, `GET /health` and an MCP `initialize` request on `/mcp` against the single endpoint of one fixture (REQ-RT-0006) and asserts each succeeds.
- [ ] Inspection of `crates/sc-runtime/src` finds one router construction in `run`, before the bind, and no wrapper type around the project's router or the rmcp service.
- [ ] Inspection of `crates/sc-runtime/src` finds no listener, port or task started for MCP.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md#req-rt-0001)
- [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)
- [REQ-RT-0006](../REQ-RT-0006/requirements.md#req-rt-0006)
- [REQ-RT-0022](../REQ-RT-0022/requirements.md#req-rt-0022)
- [REQ-RT-0016](../REQ-RT-0016/requirements.md#req-rt-0016)
- [REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021)