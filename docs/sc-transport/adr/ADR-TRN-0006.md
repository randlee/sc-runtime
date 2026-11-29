# Architecture Decision: endpoint lock guards UDS replacement and listener lifetime

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0006: endpoint lock guards UDS replacement and listener lifetime

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

A Unix domain socket (UDS) listener is a file. When a daemon process dies
without cleaning up (a crash, `kill -9`, power loss) the file stays, and the
next attempt to bind the same path fails with "address in use".
But a socket file that exists may also belong to a daemon that is alive, and
removing it cuts that daemon off from every new client. The listener-binding
function of `sc-transport` (`bind(&Endpoint)`, behind the `server` cargo
feature) cannot tell the two cases apart reliably with a connect probe.

### Decision

1. For a UDS endpoint `S`, `bind` first opens `S.lock` and attempts a
   nonblocking OS-exclusive lock. It performs no inspection or removal of
   `S` unless that lock succeeds. `S.lock` means the literal `.lock` suffix is
   appended to the complete socket path.
2. The returned `Listener` retains the endpoint lock for its lifetime. A
   competing bind that cannot acquire it returns a typed bind error and does
   not unlink, replace, chmod, or clean up `S`.
3. Once the lock is held, `bind` removes an existing stale socket file and
   binds a new socket at `S`. It does not use a connect probe or process
   check. Cleanup removes `S` only while the same listener holds `S.lock`.
   The `S.lock` file is never deleted; only the OS lock is released, avoiding
   an inode-replacement race between old and new contenders.
4. The endpoint lock complements rather than replaces
   `<instance-root>/daemon.lock`: runtime holds its instance lock before
   stores open, then `bind` acquires endpoint ownership immediately before
   touching the selected UDS path.
5. The bind rustdoc states the lock path, retention, replacement, failure,
   and cleanup behavior.
6. This decision is made in this document; the sc-runtime design states
   only that file permissions restrict access to the socket.
7. When the existing path is not a socket, `bind` returns
   `TransportError::NotASocket` and leaves the path in place.

### Rationale

A daemon that cannot restart after a crash without manual cleanup is not
acceptable.

The runtime's `<instance-root>/daemon.lock` is not sufficient:
two daemons may use different instance roots while an endpoint override makes
them target the same UDS path. Ownership must therefore be scoped to the
endpoint itself and must also protect standalone users of `sc-transport`.

### Consequences

A daemon restarts cleanly after a crash with no manual step, and endpoint
overrides cannot let a second instance unlink a live listener. The server
feature gains one small locking dependency and `Listener` retains one guard.
The lock, unlink of a stale socket, and permission change run inside
`tokio::task::spawn_blocking` during `bind`, so the async caller does not
stall a runtime worker. Drop of the listener still unlinks the socket
synchronously: `Drop` cannot await, and the unlink must happen while this
listener still holds the lock. A non-transient accept error closes the
inner socket and stops `accept` instead of retrying forever.

### Alternatives Considered

- Connect probe: try to connect to the existing socket and unlink only if
  the connection is refused. Rejected because there is a race between the
  probe and the unlink, a live but overloaded daemon can look dead, and it
  duplicates a guarantee the singleton lock already gives.
- Fail with "address in use" and leave cleanup to the caller or the user.
  Rejected because every restart after a crash would then need a manual
  step or the same unlink code copied into every caller.
- Rely only on `sc-runtime`'s instance lock. Rejected because an endpoint
  override may point two independently locked instance roots at the same
  socket.

### Implementation

Enforced by: the stale-socket, competing-owner, rustdoc, cleanup, and
no-probe criteria of [REQ-TRN-0004](../requirements/REQ-TRN-0004.md); on the caller side, the
start-up order of `sc_runtime`'s `run()`, which takes `daemon.lock` before
`bind` acquires endpoint ownership
([REQ-RT-0001](../../sc-runtime/requirements.md)).

### Related Documents

Source: decided in this document; the sc-runtime design does not state it

- [REQ-TRN-0004](../requirements/REQ-TRN-0004.md)
- [REQ-TRN-0003](../requirements/REQ-TRN-0003.md)
- [ADR-TRN-0005](ADR-TRN-0005.md)
