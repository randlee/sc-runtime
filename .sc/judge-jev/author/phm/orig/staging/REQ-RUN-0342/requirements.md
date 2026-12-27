# Requirement: A generated project commits its OpenAPI document and MCP tool list

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0342: A generated project commits its OpenAPI document and MCP tool list

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A generated project MUST commit its OpenAPI document as `api/openapi.json`.
- When `mcp` is true, a generated project MUST commit its MCP tool list as `api/mcp-tools.json`.
- One test of a generated project MUST fail when a committed file of `api/` differs from the output of the project's current routes and tools.

### Rationale

Rand 19 Dec: 'you are writing tbls/openapi, enough information'. docli renders pages from these files; rendering is outside phase-j. This one test replaces the `openapi_drift.rs` of plan section 4.3.

### Success Criteria

**Acceptance Criteria:**

- [ ] Changing a route without regenerating `api/openapi.json` fails the test.
- [ ] Changing a tool without regenerating `api/mcp-tools.json` fails the test.
- [ ] A recipe of the project's `Justfile` regenerates both files.

### Related Documents

**Requirements:**

- [REQ-RUN-0338](../REQ-RUN-0338/requirements.md)

**External References:**

- [Phase-j anchors](../../plans/phase-j/anchors.md) — ANC-002, ANC-025 (#436)
