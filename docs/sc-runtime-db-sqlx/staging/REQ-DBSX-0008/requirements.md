# Requirement: SQLx database doctor checks

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-DBSX-0008: SQLx database doctor checks

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The Postgres adapter's health probe method on its existing handle MUST return a finding stating whether it can connect to its database.
- The Postgres adapter's health probe method on its existing handle MUST return a finding stating whether its pool is exhausted.
- The MySQL adapter's health probe method on its existing handle MUST return a finding stating whether it can connect to its database.
- The MySQL adapter's health probe method on its existing handle MUST return a finding stating whether its pool is exhausted.

### Rationale

Decision D14(1) amends D5a: each SQLx adapter exposes its health probe as a method on its existing handle, with no new crate-root export or sc-command dependency edge. The template wraps each probe as a `Doctor` check under REQ-RUN-0720. The probes do not establish a new connection policy or timeout.

### Success Criteria

- [ ] For each adapter, controlled successful and failed connection outcomes produce findings that distinguish whether it can connect.
- [ ] For each adapter, controlled available and exhausted pool states produce findings that distinguish whether the pool is exhausted.
