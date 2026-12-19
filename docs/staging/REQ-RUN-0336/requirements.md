# Requirement: Template CI matrix covers each new answer combination

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0336: Template CI matrix covers each new answer combination

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- For each combination of `ui` and `mcp_app` that changes the set of generated files, the template CI workflow MUST run its generate, lint and test sequence on one answers fixture.

### Rationale

PRD-UI-11 extends the fixture matrix of REQ-RUN-0701: a variant without a fixture is a variant no test generates.

### Success Criteria

**Acceptance Criteria:**

- [ ] `wizard/fixtures/` holds one fixture for `ui = web`, one for `ui = web-desktop` and one for `mcp_app = true`.
- [ ] `.github/workflows/template.yml` runs a job for every file matching `wizard/fixtures/*.json`.

### Related Documents

The fixture matrix extended here is REQ-RUN-0701 in [docs/staging/REQ-RUN-0701/requirements.md](../REQ-RUN-0701/requirements.md); it is listed here rather than under Related because it does not yet import.

**External References:**

- [docs/plans/phase-j/anchors.md](../../plans/phase-j/anchors.md) - ANC-016, ANC-022, ANC-033 (PRD-UI-11)
