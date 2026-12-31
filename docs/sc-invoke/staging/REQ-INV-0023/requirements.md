# Requirement: A panicking env source becomes a typed run error

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0023: A panicking env source becomes a typed run error

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When a consumer `EnvSource::source` called through `spawn_blocking` panics, sc-invoke MUST return a typed run error for that run.

**MUST NOT statements:**

- sc-invoke MUST NOT let a panic in `EnvSource::source` reach the async runtime.

### Rationale

D4.8 and D13.4: unavoidable panics in consumer code are caught so one bad source cannot take down the daemon.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers an `EnvSource` whose `source` panics, invokes a job using it, receives a typed run error and then completes a second invoke on the same runtime.
