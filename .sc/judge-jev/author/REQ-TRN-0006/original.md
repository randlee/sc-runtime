## REQ-TRN-0006: Typed error `DaemonNotRunning` (`DAEMON.NOT_RUNNING`)

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

`DaemonNotRunning` carries `code: &'static str`, the endpoint and the cause;
`code()` returns `DAEMON.NOT_RUNNING`. The variant has no `suggested_action`,
no `AppName`, no `sc_observability_types::ErrorCode`, and no `Remediation`.
This crate does not name `daemon start`. a-6 maps the string to `ErrorCode`
and owns `suggested_action` for every `TransportError`.

Connect timeout and request timeout are each two seconds by default.
`Client::with_request_timeout` replaces the request timeout
([REQ-TRN-0007](requirements.md)), and the `test-hooks` constructor
`Client::new_with_test_timeouts` sets both ([REQ-TRN-0014](requirements.md)).
A timeout is `TransportError::TimedOut` (`TRANSPORT.TIMED_OUT`). A client
failure that is neither a down-daemon failure, nor a timeout, nor a decode
failure ([REQ-TRN-0018](requirements.md)) is `TransportError::Request`
(`TRANSPORT.REQUEST`). A UDS path that is a directory is `Request`. The
client only reports ([REQ-TRN-0017](requirements.md)).

The inventory of every `TransportError` variant is the error-inventory
table in [ADR-TRN-0001](architecture.md). [ADR-TRN-0003](architecture.md)
records the same table as the decision for `DaemonNotRunning`.

2026-12-20 (2.0.0): the report-only obligation moved to
[REQ-TRN-0017](requirements.md) and the decode failure to
[REQ-TRN-0018](requirements.md), so each record holds at most four
statements (ruling run-phase-j.246.11).

**MUST statements:**

- The error enum `TransportError` of the crate `sc-transport` MUST have a variant `DaemonNotRunning`.
- On a down-daemon failure, the first `get` or `post` of the client MUST return `TransportError::DaemonNotRunning`.
- `TransportError::DaemonNotRunning` MUST carry the down-daemon fields.

### Rationale

The daemon being down is the most common CLI failure. It must be told apart
from every other failure so that an agent or a person can branch on the
stable code `DAEMON.NOT_RUNNING`. The code is a `&'static str` because this
crate must not depend on `sc-observability-types` or on `sc-command`, where
`ErrorCode` and `OpError` live. a-6 maps the string and chooses
`suggested_action`, including any `daemon start` text. Which envelope a CLI
prints for the other `TransportError` variants is recorded in
[REQ-RUN-0202](../requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test on Unix constructs the client against a UDS path in a tempdir where no file exists and asserts the first `Err` returned by `get` is `TransportError::DaemonNotRunning`.
- [ ] A test on Unix does the same against a stale socket file (a listener bound and dropped without removing the file) and asserts `DaemonNotRunning`.
- [ ] A test binds `127.0.0.1:0`, records the port, closes the listener, calls the client against that port, and asserts `DaemonNotRunning`.
- [ ] Each of those three tests asserts the code equals `DAEMON.NOT_RUNNING`, the endpoint equals the endpoint passed to `Client::new`, and the cause is present.
- [ ] A same-crate unit test matches `DaemonNotRunning` exhaustively on `code`, `endpoint`, and `cause`. The error carries no application name.
- [ ] A test calls the client against a route that never responds and asserts `TimedOut`.

### Related Documents

- [REQ-TRN-0017](requirements.md): the client only reports a down daemon.
- [REQ-TRN-0018](requirements.md): the decode failure `ResponseDecode`.
- [REQ-TRN-0005](requirements.md): the client.

---

