# Requirement: Typed error `DaemonNotRunning` (`DAEMON.NOT_RUNNING`)

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0006: Typed error `DaemonNotRunning` (`DAEMON.NOT_RUNNING`)

**Status:** Active  

### Requirement Statement

- `code()` returns
   `DAEMON.NOT_RUNNING`. The `DaemonNotRunning` variant has no `suggested_action`, no
   `AppName`, no `sc_observability_types::ErrorCode`, and no `Remediation`.
   This crate does not name `daemon start`. a-6 maps the string to
   `ErrorCode` and owns `suggested_action` for every `TransportError`.
- Phase A's generated CLI is report-only.
   Deferred [REQ-RUN-0206](../../requirements.md) preserves a possible later
   optional auto-start layer outside this transport boundary.
- A body that deserialises as `T` is `Ok(T)` for every HTTP status.
- Connect timeout and request timeout are each two seconds and are not
   caller-configurable in v0.1. The extension point is `ClientOptions` in
   [ADR-TRN-0001](../adr/ADR-TRN-0001.md). A timeout is `TransportError::TimedOut`
   (`TRANSPORT.TIMED_OUT`).
- A client failure that is neither a missing socket, nor connection
   refused, nor a timeout, nor a decode failure is `TransportError::Request`
   (`TRANSPORT.REQUEST`). A UDS path that is a directory is `Request`.

The inventory of every `TransportError` variant is the error-inventory
table in [ADR-TRN-0001](../adr/ADR-TRN-0001.md). [ADR-TRN-0003](../adr/ADR-TRN-0003.md)
records the same table as the decision for `DaemonNotRunning`.

**MUST statements:**

- The error enum `TransportError` of the crate `sc-transport` MUST have a
  variant `DaemonNotRunning`.
- The client ([REQ-TRN-0005](REQ-TRN-0005.md): `Client::new`, `get`, `post`)
  MUST return `TransportError::DaemonNotRunning` from the first `get` or
  `post` when it cannot open a connection to the endpoint for one of these
  reasons: the UDS socket file does not exist; the UDS socket file exists but
  nothing is listening (connection refused); the TCP connection is refused.
- `DaemonNotRunning` MUST carry `code: &'static str`.
- The `code` field of `DaemonNotRunning` MUST be exactly
  `DAEMON.NOT_RUNNING`.
- `DaemonNotRunning` MUST carry the endpoint.
- `DaemonNotRunning` MUST carry the cause.
- A response body that cannot be deserialised into the requested type MUST
  produce `TransportError::ResponseDecode` (`TRANSPORT.RESPONSE_DECODE`),
  which carries the HTTP status, the cause, and `body_preview` (a lossy UTF-8
  prefix of at most 512 bytes of the body).

**MUST NOT statements:**

- The `Client` MUST NOT start the daemon.
- The `Client` MUST NOT spawn any process.
- The `Client` MUST NOT retry in order to wait for a daemon.

### Rationale

The daemon being down is the most common CLI failure. It must be told apart
from every other failure so that an agent or a person can branch on the
stable code `DAEMON.NOT_RUNNING`. The `Client` only reports; any later
optional auto-start layer under deferred
[REQ-RUN-0206](../../requirements.md) would act outside this boundary. The
code is a `&'static str` because this crate must not depend on
`sc-observability-types` or on `sc-command`, where `ErrorCode` and `OpError`
live. a-6 maps the string and chooses `suggested_action`, including any
`daemon start` text. Which envelope a CLI prints for the other
`TransportError` variants is recorded in
[REQ-RUN-0202](../../requirements.md).

### Success Criteria

1. A test on Unix constructs the client against a UDS path in a tempdir where
   no file exists and asserts the first `Err` returned by `get` is
   `TransportError::DaemonNotRunning`.
2. A test on Unix does the same against a stale socket file (a listener
   bound and dropped without removing the file) and asserts
   `DaemonNotRunning`.
3. A test binds `127.0.0.1:0`, records the port, closes the listener, calls
   the client against that port, and asserts `DaemonNotRunning`.
4. Each of tests 1 to 3 asserts the code equals `DAEMON.NOT_RUNNING`, the
   endpoint equals the endpoint passed to `Client::new`, and the cause is
   present. The matched fields are `code`, `endpoint`, and `cause`.
5. A same-crate unit test matches `DaemonNotRunning` exhaustively on
   `code`, `endpoint`, and `cause`. The error carries no application name.
   `Client::new` takes an `Endpoint` only.
6. A test asserts that an undecodable response body gives
   `ResponseDecode` whose `body_preview` contains that body, and that a
   non-2xx body that deserialises as `T` is `Ok(T)`.
7. Inspection of `crates/sc-transport/src` finds no use of
   `std::process::Command` or `tokio::process`.
8. A test calls the client against a route that never responds and asserts
   `TimedOut`.
