# Requirement: The ai option requires a database

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0718: The ai option requires a database

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The post-generation hook MUST refuse generation when the `ai` option is true and the `db` option is `none`.

### Rationale

ANC-020: AI state is stored through sc-storage, so the ai option requires a database; any sc-storage backend is allowed.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating with `ai` true and `db` none fails with a message naming both options; `ai` true with `db` sqlite succeeds.
