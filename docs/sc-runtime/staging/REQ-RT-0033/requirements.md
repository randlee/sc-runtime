# Requirement: The `StoresFailed` error carries the project's store failure as text

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0033: The `StoresFailed` error carries the project's store failure as text

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The `code()` accessor of a `StoresFailed` error MUST return `&'static str`.
- The `message()` accessor of a `StoresFailed` error MUST return `&str`.
- The `remediation()` accessor of a `StoresFailed` error MUST return `&str`.
- The `cause()` accessor of a `StoresFailed` error MUST return `Option<&str>`.

### Rationale

`sc-runtime` cannot name the project's store error type, so a stores failure crosses into `RuntimeError` as a stable code and text the caller can print, keeping `RuntimeError` non-generic ([REQ-RT-0007](../REQ-RT-0007/requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test whose stores closure returns an error matches the result against `RuntimeErrorKind::StoresFailed` through `kind()` and reads `code()` as `&'static str`, `message()` and `remediation()` as `&str`, and `cause()` as `Option<&str>`. The test does not call `source()` and does not downcast.

### Dependencies

**Related:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md) `RuntimeError` and `RuntimeErrorKind`.

### Implementation Notes

`StoresFailed` is non-generic. Its `message`, `remediation`, and optional `cause` are stored as `String`. The application maps its store error through `RuntimeError::stores_failed` inside the stores closure. For stores failures, `sc-runtime` does not name the foreign error type or expose it through `source()` for a downcast. Its store-error representation does not use observability types; the direct `sc-observability-types` dependency is permitted for injected logging under REQ-RUN-0309. There is no `AppName` kind and no `APP.INVALID_NAME` row. `run` does not construct `sc_transport::AppName` and does not use `unreachable!`.