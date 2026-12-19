## REQ-RT-0039: `sc-runtime` opens no database pool and runs no migration

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST NOT statements:**

- `sc-runtime` MUST NOT open a database pool.
- `sc-runtime` MUST NOT run a database migration.

### Rationale

Opening pools and running migrations happen inside the project's stores closure, in the project-owned store crates, so the framework needs no knowledge of any backend. Split from [REQ-RT-0003](../REQ-RT-0003/requirements.md). `sc-runtime` does not depend on `sqlx`; that rule and its checks are stated once, in NFR-RT-0002.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-runtime/src` finds no code that opens a database pool or runs a database migration.

### Dependencies

**Related:**

- [REQ-RT-0003](../REQ-RT-0003/requirements.md)

### Related Documents

NFR-RT-0002 (`docs/sc-runtime/staging/NFR-RT-0002/requirements.md`), not yet in Raptor format, states that `sc-runtime` does not depend on `sqlx`.

---
