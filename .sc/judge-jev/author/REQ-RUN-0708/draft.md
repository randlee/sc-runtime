# Requirement: sc-error dependency has a minimum version and no upper bound

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** Rand  

---

## REQ-RUN-0708: sc-error dependency has a minimum version and no upper bound

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The `sc-error` dependency of each published sc-runtime crate MUST have the version requirement `>=0.2.0`.

### Rationale

The owner chose a minimum version of 0.2.0 with no upper bound (ANC-004, 2026-12-27). A bare `0.2.0` requirement in Cargo means `^0.2.0`, which excludes 0.3.0 and later, so only `>=0.2.0` states no upper bound. Without an upper bound a project can take a newer `sc-error` without waiting for an sc-runtime release.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each published sc-runtime crate, `cargo metadata --format-version 1 --no-deps` reports exactly one dependency named `sc-error`, and its `req` field is `>=0.2.0`.

### Dependencies

**Related:**

- NFR-RUN-0009
- ADR-RUN-0006