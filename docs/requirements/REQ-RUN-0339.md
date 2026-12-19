# Requirement: A generated project creates its SQLite schema through sqlx migrations

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0339: A generated project creates its SQLite schema through sqlx migrations

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A generated project MUST create its SQLite schema through sqlx migrations held in the store's `migrations/` directory, as `store-postgres` and `store-mysql` do.

### Rationale

Issue #437: SQLite is the one engine that creates tables from a SQL string in source. One mechanism lets `tbls` read every engine from a migrated database.

### Success Criteria

**Acceptance Criteria:**

- [ ] `store-sqlite` holds no `CREATE TABLE` statement outside `migrations/`.
- [ ] An empty SQLite file opened by the store has every table of `migrations/`.

### Related Documents

**Requirements:**

- REQ-RUN-0308

**External References:**

- docs/plans/phase-j/anchors.md: ANC-027 (#437)