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

- The Postgres adapter's `Doctor` check MUST return a finding stating whether it can connect to its database.
- The Postgres adapter's `Doctor` check MUST return a finding stating whether its pool is exhausted.
- The MySQL adapter's `Doctor` check MUST return a finding stating whether it can connect to its database.
- The MySQL adapter's `Doctor` check MUST return a finding stating whether its pool is exhausted.

### Rationale

Decision D5a extends daemon diagnostics to both SQLx adapters. These checks use the `Doctor` trait and public registry specified by D5; they do not establish a new connection policy or timeout.

### Success Criteria

- [ ] For each adapter, controlled successful and failed connection outcomes produce findings that distinguish whether it can connect.
- [ ] For each adapter, controlled available and exhausted pool states produce findings that distinguish whether the pool is exhausted.
