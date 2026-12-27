# Requirement: Every documented item of a generated project carries a description

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0344: Every documented item of a generated project carries a description

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Every `api-types` struct of a generated project MUST carry a non-empty description.
- Every field of an `api-types` struct MUST carry a non-empty description.
- Every `#[utoipa::path]` of a generated project MUST carry a non-empty description.
- Every MCP tool of a generated project MUST carry a non-empty description.

### Rationale

doc-lead 18 Dec: the pages docli renders from the committed inputs are only as good as the descriptions in them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test fails for an empty or missing description in `api/openapi.json` or `api/mcp-tools.json`.

### Related Documents

Related requirements: REQ-RUN-0342 (committed OpenAPI document and MCP tool list), REQ-RUN-0343 and REQ-RUN-0378 (table and column descriptions), staged in docs/staging/.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) — ANC-002 ('documented api/schema out of the box'); intent deliverable A5
