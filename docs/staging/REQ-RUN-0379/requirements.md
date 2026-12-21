# Requirement: The generated MCP service is stateless

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0379: The generated MCP service is stateless

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0302 on 2026-12-19; the text is that record's MCP row. It applies only when option `mcp` is `true`.

**MUST statements:**

- The service returned by `mcp::service` MUST be an `rmcp` `StreamableHttpService` configured in stateless mode.

**MUST NOT statements:**

- The template MUST NOT contain an MCP session store.

### Rationale

The worked example of REQ-RUN-0302 is the pattern a project copies, so its MCP service carries the stateless mode the project keeps.

### Success Criteria

**Acceptance Criteria:**

- [ ] In a project generated with `mcp` equal to `true`, a test sends an MCP `tools/call` of `widget_create` to `/mcp` with no prior `initialize` request and no session header, and it succeeds.
- [ ] Inspect `template/`: it contains no MCP session manager and no session store, and `mcp::service` builds the `StreamableHttpService` in stateless mode.

### Dependencies

**Related:**

- REQ-RUN-0302
