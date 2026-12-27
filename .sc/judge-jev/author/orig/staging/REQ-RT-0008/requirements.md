# Requirement: `run()` resolves instance root and endpoint via `sc-transport`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0008: `run()` resolves instance root and endpoint via `sc-transport`

**Status:** Active  

### Requirement Statement

This item says where the daemon's lock directory and listening endpoint come
from. `sc-transport` (`crates/sc-transport`) exposes two public functions that
a daemon and a CLI both use: an instance-root function, which returns the
per-user directory for an application name or passes through an explicitly
supplied path ([REQ-TRN-0002](../../../sc-transport/requirements.md)), and an
endpoint resolver, which returns a Unix domain socket path or a TCP socket
address by taking the first of: the `--endpoint` flag value, the `SC_ENDPOINT`
environment variable, the configured endpoint, the platform default
([REQ-TRN-0001](../../../sc-transport/requirements.md)). Their sketch names are
`instance_root(app)` and `resolve_endpoint(...)`; the names are illustrative
until the contract sprint pins them. In the daemon, the component that calls
both functions is `run()` of `sc-runtime`.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../../../sc-transport/requirements.md)).

Consequence, not a separate obligation: with an explicit instance root `R`
and no endpoint override, on macOS and Linux the lock file is
`R/daemon.lock` and the socket is `R/daemon.sock`, because both come from the
one instance root.

**MUST statements:**

- `run` MUST obtain the instance root only from the sc-transport instance-root function, called with the `app` name given to `Daemon::builder` and with the explicit instance root if one was supplied.
- `run` MUST obtain the endpoint it binds only from the sc-transport endpoint resolver, called with the same instance root that `run` locks.
- When `SC_ENDPOINT` is set and no `--endpoint` flag value is supplied, the daemon MUST listen on the endpoint that `SC_ENDPOINT` names.

**MUST NOT statements:**

- The generated `daemon/src/main.rs` MUST NOT need to call the sc-transport instance-root function or the sc-transport endpoint resolver.

### Rationale

The lock lives in the instance root and, by default, so does the socket. If
`sc-runtime` computed either on its own, the lock directory and the socket
directory could diverge, and a daemon could listen where no CLI looks. One
resolver in one crate, called by both binaries with the same inputs, is what
makes the CLI find the daemon. The daemon honours `SC_ENDPOINT` because a CLI
started with the same variable resolves to that endpoint and the two would
otherwise never meet. Honouring `SC_ENDPOINT` through the resolver is not
"loading configuration" in the sense of
[REQ-RT-0001](../REQ-RT-0001/requirements.md) step 1 and
[NFR-RT-0002](../NFR-RT-0002/requirements.md).

This item is decided in this document. The design states only that the
daemon binds "through sc-transport" and that `sc-transport` owns endpoint
resolution (instance root, `--endpoint`, `SC_ENDPOINT`); it does not name the
caller or the carrier. The decision that one resolver is shared by daemon and
CLI is [ADR-TRN-0002](../../../sc-transport/architecture.md); the
template-side counterpart, that the generated `cli` and `daemon` each accept
a global `--endpoint` and resolve only through `sc-transport`, is
[REQ-RUN-0310](../../../requirements.md).

Version 1.1.0 divides the former record by concern: that `sc-runtime` has no
endpoint logic of its own is [REQ-RT-0041](../REQ-RT-0041/requirements.md),
how the endpoint inputs reach `run` is
[REQ-RT-0042](../REQ-RT-0042/requirements.md), and the shared
`TransportConfig` type is [REQ-RT-0043](../REQ-RT-0043/requirements.md).

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated
machine, never on a developer's host
([NFR-RUN-0010](../../../staging/NFR-RUN-0010/requirements.md)).

**Acceptance Criteria:**

- [ ] A `#[cfg(unix)]` test starts a daemon with an explicit instance root `R` (a tempdir) and no endpoint override, and asserts that while it serves, `R/daemon.lock` exists and is locked and `R/daemon.sock` exists and accepts a connection.
- [ ] A test starts a daemon whose `DaemonConfig` carries an explicit instance root that is a fresh tempdir and an endpoint override (a UDS path in a second tempdir on Unix; a free loopback TCP port otherwise). A client that calls the `sc-transport` resolver with the same inputs and connects to the result receives a response from that daemon, and on Unix no socket file exists at the default path `<instance-root>/daemon.sock`.
- [ ] On Unix, two daemon startups use distinct fresh instance roots but the same UDS endpoint override. The second fails before replacing the endpoint; the first remains reachable, and cleanup from the failed startup cannot remove the first daemon's socket.
- [ ] A test starts a daemon in a child process with an explicit instance root that is a fresh tempdir, with `SC_ENDPOINT` set, and with no flag value or configured endpoint; a client resolving with the same `SC_ENDPOINT` value reaches it, and `daemon.lock` exists inside that tempdir.
- [ ] Inspection of `crates/sc-runtime/src`: outside `#[cfg(test)]` code, the only source of an instance-root path is the `sc-transport` instance-root function and the only source of an endpoint value is the `sc-transport` resolver.

### Implementation Notes

`run` calls `sc_transport::resolve_endpoint_from_env` and passes the flag.
That function reads `SC_ENDPOINT`. In-process parallel tests do not set the
process environment. A child process may set `SC_ENDPOINT` when it exercises
the resolver.

### Related Documents

[REQ-TRN-0001](../../../sc-transport/requirements.md) endpoint resolver. [REQ-TRN-0002](../../../sc-transport/requirements.md) instance-root function. [ADR-TRN-0002](../../../sc-transport/architecture.md) one resolver shared by daemon and CLI. [REQ-RUN-0310](../../../requirements.md) template-side counterpart. [NFR-RUN-0010](../../../staging/NFR-RUN-0010/requirements.md) isolated child-process tests.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md) configuration loading.
- [NFR-RT-0002](../NFR-RT-0002/requirements.md)
- [REQ-RT-0041](../REQ-RT-0041/requirements.md) no endpoint logic in `sc-runtime`.
- [REQ-RT-0042](../REQ-RT-0042/requirements.md) endpoint inputs in `DaemonConfig`.
- [REQ-RT-0043](../REQ-RT-0043/requirements.md) `TransportConfig`.
