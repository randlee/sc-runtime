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

- The SQLite adapter's Doctor check MUST return findings reporting whether its writer thread is alive, whether its database file is readable, and whether its database file is writable.

### Rationale

Database diagnostics expose the SQLite writer and file access state through the shared doctor contract. The check contract is specified by REQ-CMD-0026; public registration uses REQ-CMD-0027.

### Success Criteria

- Exercise the check with controlled writer liveness and database file access states; findings report each of the three states.
