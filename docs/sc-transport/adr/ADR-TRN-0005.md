# Architecture Decision: Transport access control is UDS file permissions only

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0005: Transport access control is UDS file permissions only

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

A daemon built on `sc-transport` serves every operation of an application
over HTTP, so anything that can open a connection to its listener can run
those operations. On macOS and Linux the default listener is a Unix domain
socket (UDS) file at `<instance-root>/daemon.sock`; on Windows, for
cross-host use and for browser frontends it is TCP. `<instance-root>` is the
per-application, per-user directory resolved by sc-transport, or an
explicitly supplied path. On Unix the default base is non-empty
`XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows the base is
`LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](../requirements/REQ-TRN-0002.md)). A TCP port cannot be protected by file
permissions: any local process, and for a non-loopback address any host that
can route to it, can connect. The sc-runtime design raises bearer tokens for
TCP listeners, and `Origin` and `Host` header checks on the `/mcp` route, as
ideas only and leaves them out of the build plan. Without a recorded
decision a reader cannot tell whether a TCP listener is meant to be
protected.

### Decision

1. On a UDS listener the only access control is the permission bits of the
   socket file. After `sc-transport` binds it, the file has no access for
   group and no access for others (`mode & 0o077 == 0`,
   [REQ-TRN-0004](../requirements/REQ-TRN-0004.md)). There is no token, no peer-credential
   check and no header check.
2. A TCP listener bound by `sc-transport` is unauthenticated in v0.1. Any
   process that can reach the address can call the daemon.
3. The only TCP address `sc-transport` computes by default is the loopback
   address `127.0.0.1` (the Windows platform default). Any other TCP address
   is used only when an override (`--endpoint`, `SC_ENDPOINT`) or the
   caller's configuration names it.
4. Bearer tokens for TCP listeners, and `Origin` and `Host` checks on
   `/mcp`, are deferred. v0.1 of `sc-transport` and `sc-runtime` contains no
   such check. Adding one needs a later ADR that names this one.
5. The socket file mode is `0o600`. The mode is set on the socket file only.
   The instance-root directory is left unchanged.

### Rationale

A UDS file can be protected by ordinary file permissions, the approach
dockerd uses.

### Consequences

The default transport on macOS and Linux needs no port, no token and no
secret storage, and is private to the operating-system user. On Windows, and
wherever a project configures TCP, every local process of every user can
call the daemon; a project that configures a non-loopback address exposes
the daemon to the network with no authentication, and that is the
project's own decision and risk. A browser page can send requests to a
loopback TCP listener, because no `Origin` or `Host` check exists. These
limits are accepted for v0.1.

### Alternatives Considered

- A bearer token on TCP listeners: the daemon writes a secret to a
  user-only file and the client sends it in a header. Deferred because it
  needs token creation, storage and rotation code on both sides, and the
  default transport does not need it.
- `Origin` and `Host` header checks on `/mcp`: reject requests that come
  from a browser page or a rebound DNS name. Deferred for the same reason;
  it matters only when a daemon listens on TCP.
- UDS peer-credential checks (`SO_PEERCRED` and similar): the daemon asks
  the kernel for the connecting user id. Rejected because file permissions
  already restrict who can connect, and the call differs per platform.
- No TCP support until authentication exists. Rejected because Windows has
  no UDS client in reqwest, so Windows would have no transport at all.

### Implementation

Enforced by: the permission test of [REQ-TRN-0004](../requirements/REQ-TRN-0004.md)
(criterion 1: `mode & 0o077 == 0` after bind); the Windows default test of
[REQ-TRN-0001](../requirements/REQ-TRN-0001.md) (criterion 5: the address is `127.0.0.1`);
the `arch-qa` review agent checks that `crates/sc-transport/src` and
`crates/sc-runtime/src` contain no token, `Origin` or `Host` check and no
default TCP address other than `127.0.0.1`.

### Related Documents

Source: sc-runtime design, 2026-09-19

- [REQ-TRN-0004](../requirements/REQ-TRN-0004.md)
- [REQ-TRN-0001](../requirements/REQ-TRN-0001.md)
- [REQ-TRN-0003](../requirements/REQ-TRN-0003.md)
