# Requirement: Template CI matrix covers each new answer combination

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0336: Template CI matrix covers each new answer combination

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The template CI workflow MUST generate, lint and test one answers fixture for each combination of `ui` and `mcp_app` that changes the set of generated files.

### Rationale

PRD-UI-11 extends the fixture matrix of REQ-RUN-0701: a variant without a fixture is a variant no test generates.

### Success Criteria

**Acceptance Criteria:**

- [ ] `wizard/fixtures/` holds one fixture for `ui = web`, one for `ui = web-desktop` and one for `mcp_app = true`.
- [ ] `.github/workflows/template.yml` runs a job for every file matching `wizard/fixtures/*.json`.

### Related Documents

**Requirements:**

- REQ-RUN-0701

**External References:**

- docs/plans/phase-j/anchors.md: ANC-016, ANC-022, ANC-033 (PRD-UI-11)