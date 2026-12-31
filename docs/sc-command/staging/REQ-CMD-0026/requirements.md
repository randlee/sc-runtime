# Requirement: Doctor check contract

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CMD-0026: Doctor check contract

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The `Doctor` trait MUST expose a check name.
- The `Doctor` trait MUST expose an asynchronous `check()` method returning findings, each containing a level of `ok`, `warn`, or `error`, a message, and a hint.

### Rationale

A common check contract gives subsystem and consumer checks the same diagnostic shape.

### Success Criteria

- A consumer check exposes its name and implements the asynchronous method with findings containing the specified level, message, and hint.

### Related Documents

- REQ-CMD-0028: doctor operation execution in the daemon and skip list.
- ADR-RUN-0003: crate dependency graph and server feature.
