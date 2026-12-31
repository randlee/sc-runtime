# Requirement: Configuration thread and task creation

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## NFR-CFG-0011: Configuration thread and task creation

**Status:** Proposed

### Requirement Statement

These requirements apply to all code under `crates/sc-config/src` for the first release (v0.1).

**MUST NOT statements:**

1. sc-config MUST NOT spawn threads.
2. sc-config MUST NOT spawn tasks.

### Rationale

Configuration operations run synchronously on the calling thread. Caller-requested synchronous rereads remain permitted.

### Success Criteria

1. Inspection of `crates/sc-config/src` finds no thread-spawning call.
2. Inspection of `crates/sc-config/src` finds no task-spawning call.
