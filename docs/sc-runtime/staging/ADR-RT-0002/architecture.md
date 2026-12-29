## ADR-RT-0002: Daemon singleton by `std::fs::File::try_lock` on `daemon.lock`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  
**Decision Date:** 2026-09-19  

### Context

Only one daemon may run per instance root.
`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided (REQ-TRN-0002, `docs/sc-transport/requirements.md`).
Tests supply a tempdir. The limit exists because the daemon is the only process
allowed to open the local database and SQLite allows one writer. Singletons
are commonly implemented with a PID file or by probing the listening port.
A PID file goes stale when the process crashes, and PIDs are reused. Probing
a port or socket races: two daemons can both probe, both see nothing, and
both start. Both need clean-up code that does not run on a crash.

### Decision

`sc-runtime` takes an OS exclusive file lock, using `std::fs::File::try_lock`, on
the file `<instance-root>/daemon.lock`. The lock is taken in `run()` before
the project's stores closure is called and before any listener is bound, and
is held for the life of the process. If the lock is already held, `run()`
returns an `sc_error::Error` whose `RuntimeError::of` value is `LockHeld`, without
waiting: the attempt is a non-blocking try-lock (decided in this document; the design
states the exclusive lock but not whether the attempt waits). The crate
writes no PID file and probes no port.

### Rationale

The kernel releases an OS file lock on any exit, including a crash or
`kill -9`, so the lock cannot go stale the way a PID file does and needs no
clean-up code that a crash would skip. A try-lock on one file is atomic, so
two starting daemons cannot both succeed the way two port or socket probes
can. Taking the lock before the stores closure runs keeps a second daemon from
ever opening the local database, which SQLite allows only one writer to use,
and needs no database dependency in `sc-runtime`.

### Consequences

The kernel releases the lock on any exit, including a crash or `kill -9`, so
there is nothing to clean up and the file `daemon.lock` may stay on disk.
Holding the lock proves no other daemon for this instance root is alive, but
it does not prove ownership of an overridden endpoint outside that root.
`sc-transport` therefore acquires and retains a separate endpoint-scoped lock
before replacing a stale Unix socket
(REQ-TRN-0004 and ADR-TRN-0006 in `docs/sc-transport/`). The instance lock remains
earlier because it protects stores; the endpoint lock protects the selected
listener path. The instance guarantee covers the local instance root only; a shared Postgres store may still be written by daemons on several hosts. File-lock semantics on network
filesystems are weaker, so an instance root on such a filesystem is not
protected.

### Alternatives Considered

- **PID file**: a file holding the daemon's process id, checked at start.
  Rejected because it goes stale after a crash and PID reuse makes the check
  unreliable.
- **Port or socket probing**: try to connect, and start only if nothing
  answers. Rejected because two starters race, and a hung daemon looks
  absent.
- **A lock inside the database**: rejected because it requires opening the
  database first, which is exactly what a second daemon must never do, and
  because `sc-runtime` has no database dependency.

### Implementation

Enforced by: the two-daemon test required by
[REQ-RT-0002](../REQ-RT-0002/requirements.md): a second `run()` on the same instance root
returns the "lock held" error and its stores closure never runs.
`crates/sc-runtime/src/lock.rs` calls `std::fs::File::try_lock`.

### Related Documents

Amended by ADR-RT-0005 (`docs/sc-runtime/staging/ADR-RT-0005/architecture.md`) for the additive ready-state cleanup boundary. Source: sc-runtime design, 2026-09-19, section "Runtime architecture". Also related: REQ-TRN-0002 and REQ-TRN-0004 (`docs/sc-transport/requirements.md`) and ADR-TRN-0006 (`docs/sc-transport/architecture.md`).

**Requirements:**

- [REQ-RT-0002](../REQ-RT-0002/requirements.md)

---
