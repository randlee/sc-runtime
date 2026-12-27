# Requirement: Template CI: runs on every pull request

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0371: Template CI: runs on every pull request

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The template CI workflow MUST run on every pull request.

### Rationale

Every change is tested before merge, so a template or crate change that breaks a generated project is caught before a user meets it. Decided in REQ-RUN-0701, from which this record was split on 2026-12-19.

### Success Criteria

**Acceptance Criteria:**

- [ ] The workflow's `on:` block includes `pull_request` with no `branches` or `paths` filter.

### Related Documents

**Requirements:**

- REQ-RUN-0701
