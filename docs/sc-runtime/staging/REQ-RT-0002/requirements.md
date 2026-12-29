## REQ-RT-0002: Hard singleton through an OS lock on `daemon.lock`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../../../sc-transport/requirements.md)). Tests supply a
tempdir as the explicit path.

**MUST statements:**

- sc-runtime MUST allow at most one sc-runtime daemon to run per instance root.
- `run` MUST take the instance lock as an OS exclusive file lock with `std::fs::File::try_lock` on `<instance-root>/daemon.lock`.

**MUST NOT statements:**

- sc-runtime MUST NOT use a PID file to detect another sc-runtime daemon.
- sc-runtime MUST NOT probe a port to detect another sc-runtime daemon.

### Rationale

The daemon is the only process allowed to open the local database; two
daemons on one SQLite file would mean two writers. An OS lock is released by
the kernel whenever the process ends, including a crash, so there is no
stale-PID file to clean up and no race between checking and claiming.

Version 1.1.0 divides the former record by concern: when the lock is taken
and how long it is held is [REQ-RT-0035](../REQ-RT-0035/requirements.md),
lock contention is [REQ-RT-0036](../REQ-RT-0036/requirements.md), and a
lock failure that is not contention, with instance-root creation, is
[REQ-RT-0037](../REQ-RT-0037/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test starts one daemon on a tempdir instance root, then calls `run()` for a second daemon on the same instance root, and asserts `RuntimeError::of` on the second's error returns `LockHeld` while the first daemon still answers a request.
- [ ] A test stops the first daemon, then starts a new daemon on the same instance root, and asserts it starts successfully even though `daemon.lock` still exists on disk.
- [ ] The crate source acquires the lock with `std::fs::File::try_lock` and contains no code that writes or reads a PID file.

### Dependencies

**Related:**

- [REQ-RT-0035](../REQ-RT-0035/requirements.md)
- [REQ-RT-0036](../REQ-RT-0036/requirements.md)
- [REQ-RT-0037](../REQ-RT-0037/requirements.md)
- [REQ-RT-0007](../REQ-RT-0007/requirements.md)

### Related Documents

The instance-root location is decided by REQ-TRN-0002 in
[the sc-transport requirements](../../../sc-transport/requirements.md).

---
