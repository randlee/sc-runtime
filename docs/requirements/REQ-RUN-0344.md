# Requirement: Every documented item of a generated project carries a description

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0344: Every documented item of a generated project carries a description

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Every `api-types` struct and field, every `#[utoipa::path]` and every MCP tool of a generated project MUST carry a non-empty description.
- Every table and column in a committed `<engine>.tbls.json` MUST carry a non-empty description.

### Rationale

doc-lead 18 Dec: the pages docli renders from the committed inputs are only as good as the descriptions in them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test fails for an empty or missing description in `api/openapi.json` or `api/mcp-tools.json`.
- [ ] A test fails for an empty table or column description in a committed tbls file, read from `.tbls.yml`.

### Related Documents

**Requirements:**

- REQ-RUN-0342
- REQ-RUN-0343

**External References:**

- docs/plans/phase-j/anchors.md: ANC-002 ('documented api/schema out of the box'); intent deliverable A5