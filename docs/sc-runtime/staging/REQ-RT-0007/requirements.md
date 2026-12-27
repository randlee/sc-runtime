# Requirement: `run()` returns `sc_error::Error` with a `RuntimeError` code

**Status:** Active  
**Version:** 2.3.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RT-0007: `run()` returns `sc_error::Error` with a `RuntimeError` code

**Status:** Active  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `RuntimeError`
is the enum `sc-runtime` declares with `sc_error::error_codes!`, one variant
per row below, in place of the hand-written struct with `kind()` and
`RuntimeErrorKind`; the sc-error class replaces `kind()`. A generated variant
holds plain values only, so `run` returns `sc_error::Error`, whose source is
the underlying error. Public signatures contain no `Box<dyn Error>`. The
variants are pinned. The inventory (failure mode, stable code, cause payload, recovery
text) is in [the ADR-RT-0005 inventory](../ADR-RT-0005/architecture.md#runtime-error-inventory).

| `RuntimeError` variant | Used when |
|---|---|
| `LockHeld` | another process holds the lock on `<instance-root>/daemon.lock` |
| `StoresFailed` | the project's stores closure returned this value, code `RUNTIME.STORES_FAILED` ([REQ-RT-0033](../REQ-RT-0033/requirements.md)) |
| `InstanceFailed` | the instance root or `daemon.lock` could not be prepared, and the lock is not held |
| `EndpointFailed` | endpoint resolution failed |
| `BindFailed` | `sc-transport` could not bind the listener |
| `ServeFailed` | signal registration or serving failed |
| `RouteConflict` | the project's router already defines `GET /health`, `GET /openapi.json`, `GET /metrics`, or, when `.mcp(...)` was called, `/mcp` |
| `UiDirRelative` | `DaemonConfig.ui_dir` is a relative path ([REQ-RT-0031](../REQ-RT-0031/requirements.md)) |
| `HostEntryInvalid` | an entry of `DaemonConfig.allowed_hosts` cannot be parsed, code `RUNTIME.HOST_ENTRY_INVALID` at start-up ([ADR-RT-0006](../ADR-RT-0006/architecture.md)) |
| `HostRejected` | the router rejects a request whose `Host` matches no allowed entry, code `RUNTIME.HOST_REJECTED`, class `INVALID_INPUT`; not returned by `run` ([REQ-RT-0011](../REQ-RT-0011/requirements.md)) |
| `RequestTimeout` | the router answers a handler that ran longer than `sc_transport::HANDLER_TIMEOUT`, code `RUNTIME.REQUEST_TIMEOUT`, class `UNAVAILABLE`; not returned by `run` ([REQ-RT-0027](../REQ-RT-0027/requirements.md)) |
| `DrainTimeout` | `run` answers an in-flight handler when the drain bound expires, code `RUNTIME.DRAIN_TIMEOUT`, class `UNAVAILABLE`; not returned by `run` ([REQ-RT-0027](../REQ-RT-0027/requirements.md)) |

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../../../sc-transport/requirements.md)).

`sc_error::Error` implements `std::error::Error`, `Debug` and `Display`. The
retained underlying error is read through `source()`.

**MUST statements:**

- `run` MUST return `Result<(), sc_error::Error>`.
- `RuntimeError` MUST be the enum that the `sc_error::error_codes!` invocation of `sc-runtime` declares, with one variant per row of the table above.
- Each error that `run` returns for an underlying failure MUST have that underlying error as its `source()`.
- A caller MUST be able to tell each `RuntimeError` variant apart with `RuntimeError::of`, so that `LockHeld` is distinguishable from `BindFailed`.

### Rationale

The generated `main.rs` turns the result into an exit code and a message for
a person or an agent. "A daemon is already running" calls for a different
action from "the port is taken" or "the database would not open", so the
caller needs a variant to branch on and not a string to parse. The underlying
error is retained so the caller can print it.

Version 1.1.0 divides the former record by concern: the relative `ui_dir`
rejection is [REQ-RT-0031](../REQ-RT-0031/requirements.md), failure
reporting and variant classification are
[REQ-RT-0032](../REQ-RT-0032/requirements.md), and the `StoresFailed`
representation is [REQ-RT-0033](../REQ-RT-0033/requirements.md).

Version 1.2.0 adds the `HostEntryInvalid` variant for an unparsable
`allowed_hosts` entry, the start-up error the Host check of
[ADR-RT-0006](../ADR-RT-0006/architecture.md) needs; like `UiDirRelative`,
it is DaemonConfig validation with its own code.

Version 1.3.0 links [REQ-RT-0044](../REQ-RT-0044/requirements.md), which
records that the `RuntimeError` enum implements `Clone`, `PartialEq` and `Eq`; it is a
separate record because this one already holds four MUST statements.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test holds the lock, calls `run`, and asserts that `RuntimeError::of` on the result returns `LockHeld`.
- [ ] A test that makes the bind fail (TCP port already in use) asserts that `RuntimeError::of` on the result returns `BindFailed`.
- [ ] A test makes the bind fail and asserts that `source()` of the returned error is the underlying bind error.
- [ ] A compile-time assertion in the tests checks `sc_error::Error: std::error::Error + Send + Sync + 'static`.

### Implementation Notes

A `RuntimeError` variant holds plain values only (phase-m decision D2). An
underlying I/O, transport or stores-closure error is the `source()` of the
returned `sc_error::Error`, and the sc-error class replaces the former
`kind()`; there are no `cause()` or `transport()` accessors and no `IoCause`
wrapper ([NFR-RT-0001](../../requirements.md)). Version 2.1.0 adds the
`HostRejected`, `RequestTimeout` and `DrainTimeout` variants, whose codes
answer a request rather than end `run` (phase-m decision D13), and names the
`StoresFailed` code. Version 2.2.0 points the inventory link at the ADR-RT-0005
runtime error inventory, which now lists every variant of the table. Version 2.3.0 (phase-m decision D54) drops drain-backstop expiry from `ServeFailed`: after drain expiry `run` returns `Ok(())` ([REQ-RT-0025](../REQ-RT-0025/requirements.md), [REQ-RT-0027](../REQ-RT-0027/requirements.md)).

### Related Documents

**Requirements:**

- [REQ-RT-0031](../REQ-RT-0031/requirements.md)
- [REQ-RT-0032](../REQ-RT-0032/requirements.md)
- [REQ-RT-0033](../REQ-RT-0033/requirements.md)
- [REQ-RT-0044](../REQ-RT-0044/requirements.md)
- [NFR-RT-0001](../../requirements.md)
