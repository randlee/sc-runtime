# Requirement: Release `0.7.0`: tagged commit passes the combined fixture and pins `0.7.0`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0374: Release `0.7.0`: tagged commit passes the combined fixture and pins `0.7.0`

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The combined fixture MUST be green at the release tag commit.
- Each template pin MUST name version `0.7.0` at the release tag commit.

### Rationale

This record carries the release `0.7.0` amendment made to [REQ-RUN-0702](../REQ-RUN-0702/requirements.md) in phase-j; REQ-RUN-0702 keeps the earlier release obligations. The combined fixture holds every phase-j template option, so it is the one fixture that proves them together; the pins make a newly generated project use the released version.

### Success Criteria

**Acceptance Criteria:**

- [ ] The template CI workflow run for the release tag commit is green for the combined fixture.
- [ ] At the release tag commit, `template/Cargo.toml`, `template/workspace.template.toml` and `template/ui/package.json` each name `0.7.0` for this repository's packages.

### Related Documents

- [REQ-RUN-0373](../REQ-RUN-0373/requirements.md) - packages published by release `0.7.0`.
- [REQ-RUN-0701](../REQ-RUN-0701/requirements.md) - the template CI workflow.

---
