# Requirement: MCP mounted at /mcp without session state of the runtime

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0022: MCP mounted at /mcp without session state of the runtime

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When `.mcp(...)` was called, `sc-runtime` MUST pass the rmcp service mounted with `.mcp(...)`, unwrapped, to `Router::nest_service("/mcp", service)`.

**MUST NOT statements:**

- `sc-runtime` MUST NOT hold MCP session state of its own.

### Rationale

The rmcp service is the Streamable HTTP service (`StreamableHttpService`) returned by the MCP closure. Configuring it in stateless mode is done by the generated project's `mcp::service` and is required of the template by [REQ-RUN-0302](../../../requirements.md#req-run-0302); `sc-runtime` mounts what it is given. Split from [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004); the shape is [ADR-RUN-0202](../../../architecture.md#adr-run-0202).

### Success Criteria

**Acceptance Criteria:**

- [ ] A `DaemonFixture` test built with an MCP closure sends an MCP `initialize` request over HTTP to `/mcp` and asserts a successful MCP response.
- [ ] Inspection of `crates/sc-runtime/src` finds no MCP session manager, session store or session identifier handling.
- [ ] Inspection of `crates/sc-runtime/src` finds the rmcp service passed to `nest_service` with no wrapper type of `sc-runtime`.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)
- [REQ-RT-0020](../REQ-RT-0020/requirements.md#req-rt-0020)
- [REQ-RUN-0302](../../../requirements.md#req-run-0302)