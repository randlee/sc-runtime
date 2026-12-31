# Requirement: SQLite doctor check

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-DBSQ-0102: SQLite doctor check

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The SQLite adapter MUST provide a health probe method on its existing database handle that returns findings reporting three health states: writer-thread liveness, database-file readability and database-file writability.

### Rationale

The probe exposes SQLite writer and file access state without adding a crate-root export or an sc-command dependency. The template wraps the probe as a Doctor check under REQ-RUN-0720. REQ-DBSQ-0021, the database rows of REQ-RUN-0005 and ADR-RUN-0003 retain their existing adapter boundaries.

### Success Criteria

- Exercise the existing handle’s health probe method with controlled writer liveness and database file access states; findings report each of the three states.
