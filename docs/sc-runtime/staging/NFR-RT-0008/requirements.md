# Requirement: `mcp_request_body` reads only the retained original MCP POST body

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RT-0008: `mcp_request_body` reads only the retained original MCP POST body

**Status:** Active  

### Requirement Statement

**MUST statements:**

- For an ordinary RMCP HTTP request, `mcp_request_body` MUST return the original JSON POST body bytes that `sc-runtime` retained privately.
- For any other request, `mcp_request_body` MUST return `None`.
- Retaining the body of an ordinary RMCP HTTP request MUST leave its retained request context unchanged.

**MUST NOT statements:**

- `sc-runtime` MUST NOT apply a global duplicate-key rule to MCP JSON payloads.

### Rationale

The retained request context is the service's configured byte cap, the
original headers, the original body bytes and the absolute deadline.

The application owns canonical DTO validation and arbitrary JSON payload
semantics, so it needs the bytes the client sent, not a re-serialized value.
`sc-runtime` only hands those bytes over; adding a duplicate-key rule or a
command registry would take that ownership away from the application.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test sends a JSON POST to the mounted rmcp service whose body has non-canonical spacing, reads `mcp_request_body(&parts)` in the handler, and asserts the returned bytes equal the sent body.
- [ ] A test calls `mcp_request_body` on the `Parts` of a request that was not an ordinary RMCP HTTP POST and asserts it returns `None`.
- [ ] A test sends a JSON object with a duplicated key and asserts the request reaches the application with both keys present in the returned bytes.
- [ ] Review of the attachment type in `crates/sc-runtime/src` finds fields for the configured byte cap, the original headers, the original body bytes and the absolute deadline.

### Dependencies

**Related:**

- [NFR-RT-0001](../../requirements.md)
- [NFR-RT-0003](../NFR-RT-0003/requirements.md)
- [NFR-RT-0004](../NFR-RT-0004/requirements.md)

### Implementation Notes

Normal `serde_json` is unnecessary and remains outside NFR-RT-0003's exact
dependency budget; JSON parsers used only in runtime tests are dev edges.

### Related Documents

This accessor is the sole free-function exception in NFR-RT-0001
([requirements](../../requirements.md)), which also forbids a command
registry. The dependency budget is
[NFR-RT-0003](../NFR-RT-0003/requirements.md). This text was the Phase C
raw-input clarification appended to
[NFR-RT-0004](../NFR-RT-0004/requirements.md) (commit 509a08b, 2026-11-04).

---
