# Requirement: Every table and column of a committed tbls file carries a description

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0378: Every table and column of a committed tbls file carries a description

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Every table in a committed `<engine>.tbls.json` MUST carry a non-empty description.
- Every column in a committed `<engine>.tbls.json` MUST carry a non-empty description.

### Rationale

doc-lead 18 Dec: the pages docli renders from the committed inputs are only as good as the descriptions in them. Split from REQ-RUN-0344 by concern (pyr ruling, 19 Dec).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test fails for an empty table or column description in a committed tbls file, read from `.tbls.yml`.

### Related Documents

Related requirements: REQ-RUN-0344 (API-surface descriptions) and REQ-RUN-0343, staged in docs/staging/.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) — ANC-002 ('documented api/schema out of the box'); intent deliverable A5
