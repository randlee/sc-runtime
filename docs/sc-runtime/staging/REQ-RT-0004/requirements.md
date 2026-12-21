# Requirement: Built-in routes and their priority over project routes

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0004: Built-in routes and their priority over project routes

**Status:** Active  

### Requirement Statement

**MUST statements:**

- `sc-runtime` MUST mount on the router a `GET /health` route that returns status 200 with the `sc_command` success envelope whose data is `{ "status": "ok" }`.
- `sc-runtime` MUST mount on the router a `GET /metrics` route that returns the router's request and server-error counters.
- When a project route overlaps a reserved route, `run` MUST return a `RuntimeError` whose `kind()` is `RuntimeErrorKind::RouteConflict` before it mounts a reserved route or binds a listener.

**MUST NOT statements:**

- When `.mcp(...)` was not called, `sc-runtime` MUST NOT mount anything at `/mcp`.

### Rationale

The built-in routes give every daemon the same health, metrics, OpenAPI and MCP paths, so a project route must not take one of them; checking before mounting means axum never panics on the later `route` or `nest_service`, and the error code is `RUNTIME.ROUTE_CONFLICT`. The stores closure has already run when the check happens, because lock-then-stores-then-routes is the binding start-up order ([REQ-RT-0001](../REQ-RT-0001/requirements.md#req-rt-0001)). With nothing mounted at `/mcp` and no project route or fallback there, axum answers HTTP 404. The `/health` body is the conversion of `sc_command::Envelope::success` through the server-feature Axum `IntoResponse`, the `sc_command` item `crates/sc-runtime/src` uses. The product-level rule that one listener serves routes, OpenAPI, health and `/mcp` is [REQ-RUN-0205](../../../requirements.md#req-run-0205); the shape is [ADR-RUN-0202](../../../architecture.md#adr-run-0202), with the facts still to verify held in [ADR-RUN-0203](../../../architecture.md#adr-run-0203). Split from the original record: the one router is [REQ-RT-0020](../REQ-RT-0020/requirements.md#req-rt-0020), the project route source and generated OpenAPI document [REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021), and MCP mounting and statelessness [REQ-RT-0022](../REQ-RT-0022/requirements.md#req-rt-0022).

### Success Criteria

**Acceptance Criteria:**

- [ ] A `DaemonFixture` test sends `GET /health` and asserts status 200 and the `sc_command` success envelope whose data is `{ "status": "ok" }`.
- [ ] A `DaemonFixture` test sends a project request and then `GET /metrics`, and asserts the response contains the request and server-error counters.
- [ ] A test whose project `OpenApiRouter` registers `GET /health` asserts `run` returns an error with `kind()` `RuntimeErrorKind::RouteConflict` and code `RUNTIME.ROUTE_CONFLICT`, does not panic, and binds no listener.
- [ ] A `DaemonFixture` test built without an MCP closure requests `/mcp` and asserts HTTP 404.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md#req-rt-0001)
- [REQ-RT-0013](../REQ-RT-0013/requirements.md#req-rt-0013)
- [REQ-RT-0014](../REQ-RT-0014/requirements.md#req-rt-0014)
- [REQ-RT-0020](../REQ-RT-0020/requirements.md#req-rt-0020)
- [REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021)
- [REQ-RT-0022](../REQ-RT-0022/requirements.md#req-rt-0022)