# Requirement: `run()` returns `sc_error::Error` with a `RuntimeError` code

**Status:** Active  
**Version:** 2.0.0  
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
text) is in [the crate architecture](../../architecture.md#runtime-error-inventory).

| `RuntimeError` variant | Returned when |
|---|---|
| `LockHeld` | another process holds the lock on `<instance-root>/daemon.lock` |
| `StoresFailed` | the project's stores closure returned this value ([REQ-RT-0033](../REQ-RT-0033/requirements.md)) |
| `InstanceFailed` | the instance root or `daemon.lock` could not be prepared, and the lock is not held |
| `EndpointFailed` | endpoint resolution failed |
| `BindFailed` | `sc-transport` could not bind the listener |
| `ServeFailed` | signal registration or serving failed, or the graceful-drain backstop expired |
| `RouteConflict` | the project's router already defines `GET /health`, `GET /openapi.json`, `GET /metrics`, or, when `.mcp(...)` was called, `/mcp` |
| `UiDirRelative` | `DaemonConfig.ui_dir` is a relative path ([REQ-RT-0031](../REQ-RT-0031/requirements.md)) |
| `HostEntryInvalid` | an entry of `DaemonConfig.allowed_hosts` cannot be parsed, code `RUNTIME.HOST_ENTRY_INVALID` at start-up ([ADR-RT-0006](../ADR-RT-0006/architecture.md)) |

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
caller needs a kind to branch on and not a string to parse. The underlying
error is retained so the caller can print it.

Version 1.1.0 divides the former record by concern: the relative `ui_dir`
rejection is [REQ-RT-0031](../REQ-RT-0031/requirements.md), failure
reporting and kind classification are
[REQ-RT-0032](../REQ-RT-0032/requirements.md), and the `StoresFailed`
representation is [REQ-RT-0033](../REQ-RT-0033/requirements.md).

Version 1.2.0 adds the `HostEntryInvalid` kind for an unparsable
`allowed_hosts` entry, the start-up error the Host check of
[ADR-RT-0006](../ADR-RT-0006/architecture.md) needs; like `UiDirRelative`,
it is DaemonConfig validation with its own code.

Version 1.3.0 links [REQ-RT-0044](../REQ-RT-0044/requirements.md), which
records that `RuntimeError` implements `Clone`, `PartialEq` and `Eq`; it is a
separate record because this one already holds four MUST statements.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test holds the lock, calls `run`, and asserts that `RuntimeError::of` on the result returns `LockHeld`.
- [ ] A test that makes the bind fail (TCP port already in use) asserts that `RuntimeError::of` on the result returns `BindFailed`.
- [ ] A test makes `run` fail and reads both `cause()` and `source()` from the returned error.
- [ ] A compile-time assertion in the tests checks `RuntimeError: std::error::Error + Send + Sync + 'static`.

### Implementation Notes

`transport()` exposes a retained structured transport failure when present.
I/O failures retain an internal `IoCause` wrapper; it is not a facade type
([NFR-RT-0001](../../requirements.md)). Callers read cause text through
`cause()` and the underlying error through `std::error::Error::source`.

### Related Documents

**Requirements:**

- [REQ-RT-0031](../REQ-RT-0031/requirements.md)
- [REQ-RT-0032](../REQ-RT-0032/requirements.md)
- [REQ-RT-0033](../REQ-RT-0033/requirements.md)
- [REQ-RT-0044](../REQ-RT-0044/requirements.md)
- [NFR-RT-0001](../../requirements.md)
