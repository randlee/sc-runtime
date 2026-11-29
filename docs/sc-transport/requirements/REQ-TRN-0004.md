# Requirement: UDS socket file permissions and stale-file replacement

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0004: UDS socket file permissions and stale-file replacement

**Status:** Active  

### Requirement Statement

This requirement applies to the listener-binding function of the crate
`sc-transport` (sketched as `bind(&Endpoint)`, behind the `server` cargo
feature) when the endpoint is a UDS path.

The socket file's permission bits are the only access control on a UDS
listener ([ADR-TRN-0005](../adr/ADR-TRN-0005.md)).

The endpoint-lock path is formed by appending the literal `.lock` to the
full socket path, not by replacing its extension.

The endpoint lock is distinct from `<instance-root>/daemon.lock`: the
runtime lock serializes one application instance before stores open, while
the endpoint lock protects an arbitrary overridden UDS path shared by
otherwise different instance roots. The endpoint-lock file is never
deleted; releasing the OS lock is sufficient and avoids a remove/recreate
inode race.

The endpoint-lock, stale-file replacement and cleanup statements are decided
in this document ([ADR-TRN-0006](../adr/ADR-TRN-0006.md)); the sc-runtime design states only that
file permissions restrict access to the user.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path. On Unix the default base is
non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows it
is `LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](REQ-TRN-0002.md)). `instance_root` does not create it.

Removing the old file and setting the permissions happen once, at bind time.
They are outside the request path, so they do not conflict with the rule
that request handling never blocks ([NFR-RUN-0002](../../requirements.md)).

The socket file mode is `0o600`. The mode is set on the socket file only.
The instance-root directory is left unchanged. When the existing path is not
a socket, `bind` returns `TransportError::NotASocket`
(`TRANSPORT.NOT_A_SOCKET`) and leaves the path in place.

**MUST statements:**

- After a successful bind the socket file MUST be accessible only to the
  operating-system user that owns the process: the file's permission bits for
  group and for others MUST all be zero (`mode & 0o077 == 0`).
- Before inspecting or removing an existing UDS socket file, `bind` MUST
  acquire a nonblocking OS-exclusive endpoint lock at the sibling path
  `<socket-path>.lock`.
- The returned `Listener` MUST retain the endpoint lock for its lifetime.
- Once it holds the endpoint lock, `bind` MUST remove an existing stale
  socket file.
- Once it holds the endpoint lock, `bind` MUST bind the new socket at the
  same path as the stale socket file it removed.
- Cleanup MUST remove the socket only while the same `Listener` still holds
  the endpoint lock.

**MUST NOT statements:**

- Failure to acquire the endpoint lock is a typed bind error and MUST NOT
  inspect, remove, or replace the socket file.
- `bind` MUST NOT fail with "address in use" merely because a socket file
  was left by a process that no longer holds the endpoint lock.
- `bind` MUST NOT use a connect probe or process check to infer liveness.
- A failed competing bind or its cleanup MUST NOT remove another listener's
  socket.

### Rationale

File permissions are the only access control on the default transport, so a
socket that other users can open would expose the daemon to them. A leftover
socket file would make every restart after a crash fail with "address in
use". Replacing it is safe only after acquiring ownership scoped to the
endpoint itself. An instance-root lock is insufficient because two distinct
instance roots may resolve to the same overridden socket path.

### Success Criteria

1. A test (`#[cfg(unix)]`, `--features server`) binds a UDS endpoint in a
   tempdir, reads the socket file's metadata, and asserts
   `mode & 0o077 == 0`.
2. A test (`#[cfg(unix)]`, `--features server`) creates a stale socket file
   by binding a `std::os::unix::net::UnixListener` at a tempdir path and
   dropping it without removing the file, then calls the crate's bind on the
   same path and asserts `Ok`.
3. The same test then serves a router on the new listener and asserts a
   request over the socket gets status 200.
4. A first listener binds a UDS path. A second bind of that same path fails
   without unlinking it; a request still reaches the first listener. Dropping
   the failed result cannot remove the first listener's socket.
5. `cargo doc -p sc-transport --features server` states the endpoint-lock
   path, retention lifetime, stale-file replacement, and cleanup rule.
6. Inspection finds no connect probe or process check before stale-file
   removal, and proves the endpoint lock is acquired first and retained by
   `Listener`; no path deletes the endpoint-lock file.
