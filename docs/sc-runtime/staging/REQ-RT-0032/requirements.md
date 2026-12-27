# Requirement: `run` reports every failure as an error of the matching `RuntimeError` variant

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RT-0032: `run` reports every failure as an error of the matching `RuntimeError` variant

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `RuntimeError` is the enum
`sc-runtime` declares with `sc_error::error_codes!`, and `run` returns
`sc_error::Error`, read with `RuntimeError::of`.

**MUST statements:**

- Every failure of `run` MUST be returned as an `Err` holding an `sc_error::Error`.
- When `run` cannot resolve the instance root or open `daemon.lock`, it MUST return an error whose `RuntimeError::of` value is `InstanceFailed`, not `LockHeld`.
- When `run` cannot parse or resolve the endpoint, it MUST return an error whose `RuntimeError::of` value is `EndpointFailed`, not `BindFailed`.

**MUST NOT statements:**

- `run` MUST NOT call `std::process::exit`.

### Rationale

Mapping the result to an exit code is done by the project's `main`, which needs the failure as a value. A variant that names the real cause lets the caller act on it: a missing instance directory is not another running daemon, and a malformed endpoint is not a taken port. That `run` does not panic is [NFR-RT-0004](../../requirements.md); the error type and its variants are [REQ-RT-0007](../REQ-RT-0007/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test passes an explicit instance root that is a regular file, not a directory, calls `run`, and asserts `InstanceFailed`, that the error is not `LockHeld`, and that the stores closure was never called.
- [ ] A test supplies an endpoint override that cannot be parsed as an endpoint, calls `run`, and asserts `EndpointFailed` and that no listener was bound.
- [ ] A test covers `ServeFailed`, or, if no deterministic trigger exists, an inspection confirms the error from `axum::serve` is mapped to `ServeFailed` and to no other variant.
- [ ] An inspection of the `sc-runtime` source finds no call of `std::process::exit`.

### Dependencies

**Related:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md) `RuntimeError`.