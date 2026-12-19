## ADR-RT-0004: `DaemonFixture` runs the real daemon

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  
**Decision Date:** 2026-09-19  

2026-12-19 Phase J amendment (PRD-UI-01, `docs/plans/phase-j/ui-presentations-prd.md` §7.1): point 4 of the Decision now stops the fixture's daemon through its own token passed to the public `DaemonBuilder::shutdown_on` instead of a crate-private trigger; it still never sends a process signal.

Source: sc-runtime design, 2026-09-19, section "The crates" (`DaemonFixture` starts a daemon on a tempdir instance root per test)  

### Context

Generated projects test each operation through REST, MCP and the CLI client.
Test fixtures often take a shortcut, such as calling the axum router
in-process with no listener. Such tests skip the lock, the bind, the
transport and shutdown, and drift from production behaviour without anyone
noticing. A single daemon shared by all tests in a binary avoids the start-up
cost but makes tests share a database and a socket, so they cannot run in
parallel or in isolation.

### Decision

`sc_runtime::testing::DaemonFixture` starts a daemon through the same
`Daemon::builder()` path as production, on a fresh temporary directory used
as the instance root, with a real `daemon.lock`, a real listener bound
through `sc-transport`, and a real `sc_transport::Client` connected to it.
There is one daemon per fixture and one fixture per test. There is no
in-memory or listener-less mode. The name is illustrative until the contract
sprint pins it.

The design states only that the fixture starts a daemon on a tempdir instance
root per test so tests run in parallel. The following points are decided in
this document:

1. the fixture exposes a connected `sc_transport::Client`;
2. the fixture also exposes its resolved endpoint in the string form accepted
   by `--endpoint` and `SC_ENDPOINT`, and its instance-root path, so a test
   can point an MCP client at it, or, on an isolated machine, the CLI binary;
3. one fixture per test, and no in-memory mode;
4. the fixture stops its daemon by cancelling its own `CancellationToken`,
   which it passed to the public `DaemonBuilder::shutdown_on`
   ([REQ-RT-0009](../REQ-RT-0009/requirements.md)); this runs the same
   shutdown sequence a signal starts
   ([REQ-RT-0005](../REQ-RT-0005/requirements.md)), and the fixture never
   sends a process signal;
5. dropping the fixture stops the daemon, and drop (or an explicit async
   shutdown) returns only after the listener is closed.

On Windows the fixture does not invent an endpoint. The caller sets
`endpoint_flag`, `transport.endpoint`, or `transport.tcp_port` before
`start_with`. A fresh temporary instance root still isolates the lock file. The
fixture module is behind the non-default `test-util` feature.

### Rationale

A fixture that takes a shortcut, such as calling the axum router in-process
with no listener, skips the lock, the bind, the transport and shutdown, the
parts most likely to differ between test and production, and so drifts from
production behaviour without anyone noticing. Starting the daemon through the
same `Daemon::builder()` path makes every test exercise those parts. One
daemon per fixture and one fixture per test, each on its own temporary
instance root, keeps tests from sharing a database and a socket, so they can
run in parallel and in isolation, as the repo-level rule that every test uses
its own tempdir instance root requires.

### Consequences

Every test exercises lock, bind, transport and shutdown. On platforms whose
default endpoint is a Unix domain socket (macOS and Linux), each fixture has
its own instance root and so shares no socket, lock or database file with any
other, and fixtures run in parallel in one test binary. On Windows the lock
and database files are isolated the same way. Endpoint isolation on Windows
is the caller's endpoint value. Each fixture costs a tempdir and a
socket, which is cheap enough for that. A bug in start-up or shutdown shows
up as a failure in many tests at once, which is the intended signal.

### Alternatives Considered

- **An in-memory router mode** that calls the router with no listener:
  rejected because it skips lock, bind, transport and shutdown, the parts
  most likely to differ between test and production.
- **One shared daemon per test binary**: rejected because tests would share
  state and a socket, could not run in parallel safely, and would break the
  repo-level rule that every test uses its own tempdir instance root.

### Implementation

Enforced by: `req-qa` requirements review of the tests required by
[REQ-RT-0030](../REQ-RT-0030/requirements.md) (the concurrent-fixtures test) and
[REQ-RT-0006](../REQ-RT-0006/requirements.md) (the `SC_ENDPOINT` child-process
test and the stop-one-of-two test);
inspection that `DaemonFixture` calls `Daemon::builder()` and has no separate
serve path.

### Related Documents

Also related: NFR-RUN-0005 (`docs/requirements.md`).

**Requirements:**

- [REQ-RT-0006](../REQ-RT-0006/requirements.md)
- [REQ-RT-0030](../REQ-RT-0030/requirements.md)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0009](../REQ-RT-0009/requirements.md)
- [REQ-RT-0029](../REQ-RT-0029/requirements.md)
