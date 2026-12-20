# Requirement: A generated project creates its SQLite schema through sqlx migrations

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0339: A generated project creates its SQLite schema through sqlx migrations

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- A generated project MUST create its SQLite schema through sqlx migrations held in the `migrations/` directory of its `store-sqlite` crate.

### Rationale

Issue #437: SQLite is the one engine that creates tables from a SQL string in source, while `store-postgres` and `store-mysql` already apply sqlx migrations from their `migrations/` directories. One mechanism lets `tbls` read every engine from a migrated database.

### Success Criteria

**Acceptance Criteria:**

- [ ] `store-sqlite` holds no `CREATE TABLE` statement outside `migrations/`.
- [ ] An empty SQLite file opened by the store has every table of `migrations/`.

### Dependencies

**Related:**

- [REQ-RUN-0308](../../requirements.md#req-run-0308)

### Related Documents

Phase J anchor ANC-027 (issue #437) in `docs/plans/phase-j/anchors.md`.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) — ANC-027 (#437)
