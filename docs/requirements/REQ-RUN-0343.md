# Requirement: Each database's schema folder holds one tbls file per engine

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0343: Each database's schema folder holds one tbls file per engine

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- For each database of a generated project, `schema/<database>/` MUST hold one `<engine>.tbls.json` for each engine the database runs on, written by the pinned `tbls`.
- `<database>` MUST be named after the database's configured store.
- CI of a generated project MUST fail when a committed `<engine>.tbls.json` differs from a fresh run of the pinned `tbls` on that engine, freshly migrated.

### Rationale

Rand 18 Dec: a name such as `sqlite` fails when an app has two or three SQLite databases, and one folder per database lets docli see that sqlite and postgres hold the same data. Database layout (REQ-RUN-0326) decides which engines a database runs on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `db = sqlite-postgres` project holds `schema/<database>/sqlite.tbls.json` and `schema/<database>/postgres.tbls.json`.
- [ ] The `tbls` version and its checksum are pinned in one file of the project.
- [ ] Changing a migration without regenerating its tbls file fails the staleness check.

### Related Documents

**Requirements:**

- REQ-RUN-0326
- REQ-RUN-0340

**External References:**

- docs/plans/phase-j/anchors.md: ANC-005, ANC-006, ANC-025, ANC-030