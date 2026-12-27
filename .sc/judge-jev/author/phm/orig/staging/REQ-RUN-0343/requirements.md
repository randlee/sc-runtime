# Requirement: Each database's schema folder holds one tbls file per engine

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0343: Each database's schema folder holds one tbls file per engine

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- For each database of a generated project, `schema/<database>/` MUST hold one `<engine>.tbls.json` for each engine the database runs on, written by the pinned `tbls`.
- The `<database>` part of each `schema/<database>/` folder MUST be the name of that database's configured store.
- CI of a generated project MUST fail when a committed `<engine>.tbls.json` differs from the output of the pinned `tbls` run on a migrated database of that engine.

### Rationale

Rand 18 Dec: a name such as `sqlite` fails when an app has two or three SQLite databases, and one folder per database lets docli see that sqlite and postgres hold the same data. Database layout (REQ-RUN-0326) decides which engines a database runs on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `db = sqlite-postgres` project holds `schema/<database>/sqlite.tbls.json` and `schema/<database>/postgres.tbls.json`.
- [ ] The `tbls` version and its checksum are pinned in one file of the project.
- [ ] Changing a migration without regenerating its tbls file fails the staleness check.

### Dependencies

**Related:**

- [REQ-RUN-0340](../REQ-RUN-0340/requirements.md#req-run-0340-membershiptoml-is-checked-against-the-migrated-schema-of-every-engine)

### Related Documents

Also related: REQ-RUN-0326 (database layouts of a new application), in docs/requirements.md.

**External References:**

- [Phase J anchors](../../plans/phase-j/anchors.md) ANC-005, ANC-006, ANC-025, ANC-030
