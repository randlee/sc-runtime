# Requirement: AI state is stored through sc-storage

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0001: AI state is stored through sc-storage

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST store its sessions, runs, events and approvals only through `sc-storage`.

### Rationale

AI-12 and ANC-012 store all AI state through `sc-storage`; ANC-020 allows any `sc-storage` backend, so nothing in `sc-ai` may tie it to one database.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-ai -e normal` lists no database driver crate.
- [ ] The `sc-storage` contract tests pass for the sc-ai session, run, event and approval rows on SQLite.
