# Requirement: Configuration thread and task creation

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-CFG-0011: Configuration thread and task creation

**Status:** Proposed

### Requirement Statement

These requirements apply to all code under `crates/sc-config/src` for the first release (v0.1).

**MUST statements:**

1. sc-config resolution and caching in this release MUST complete on the calling thread.

### Rationale

D13.9: threads and tasks are not built in this release and not forbidden (PRD-ENG-5), so the record states the built behaviour. Caller-requested synchronous rereads remain permitted.

### Success Criteria

1. A test records the calling thread's id and observes that resolution and cache loads complete before the call returns on that thread.
