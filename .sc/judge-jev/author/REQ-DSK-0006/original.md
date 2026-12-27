## REQ-DSK-0006: Desktop shell aborts a host task that misses the stop deadline

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

**MUST statements:**

- When the host task has not finished within `HOST_LIFECYCLE_TIMEOUT` of a `Bridge` method starting to wait for it, that method MUST abort the host task before it returns.
- When a `Bridge` method aborts the host task at `HOST_LIFECYCLE_TIMEOUT`, that method MUST return an `OpError` whose `code` is `DESKTOP.HOST_FAILED` and whose `message` is `host did not stop before deadline`.

### Rationale

A host that ignores its cancellation token would otherwise keep `Bridge::shutdown`, and the window close that waits on it, from ever returning. The abort is a failure only the bridge can see, so it is the third `DESKTOP.HOST_FAILED` case beside a panicked host and a host that ended `Ok` before binding (REQ-DSK-0002; finding run-phase-j.289, bead run-phase-j.283.6, wave architect hex-arch-1). `HOST_LIFECYCLE_TIMEOUT` exceeds sc-runtime's drain window so a daemon that drains normally finishes its cleanup before the abort. This record holds the stop-deadline behaviour split from REQ-DSK-0002, which holds four MUST statements.

### Success Criteria

**Acceptance Criteria:**

- [x] A unit test on a paused clock joins a host task that ignores cancellation and gets an `OpError` with code `DESKTOP.HOST_FAILED`, and the host task is dropped before the join returns. (`shutdown_deadline_aborts_a_host_that_ignores_cancel`, `crates/sc-runtime-desktop/src/bridge.rs`)
- [ ] A test asserts that the `message` of the stop-deadline error is `host did not stop before deadline`.

### Dependencies

**Requires:**

- REQ-DSK-0002

### Product Applicability

**Applies To:**

- the crate `sc-runtime-desktop`

### Implementation Notes

**Key Considerations:**

- `joined()` in `crates/sc-runtime-desktop/src/bridge.rs` waits for the host task under `tokio::time::timeout(HOST_LIFECYCLE_TIMEOUT, ...)`; on expiry it calls `abort()`, awaits the aborted task and returns `host_failed("host did not stop before deadline")`. `Bridge::shutdown` and the `Bridge::attach_or_host` paths that stop a started host join through it.
- `HOST_LIFECYCLE_TIMEOUT` is a private constant of `sc-runtime-desktop`, chosen above sc-runtime's 30 s drain (`full_daemon_drain_finishes_before_host_stop_deadline`).

### Test Strategy

**Test Types:**

- unit tests on a paused Tokio clock, with no window

### Related Documents

**Design Documents:**

- [REQ-DSK-0002](#req-dsk-0002-desktop-shell-passes-through-the-hosts-error-and-reports-bridge-detected-failures-and-a-timed-out-call-with-their-own-codes) (the other `DESKTOP.HOST_FAILED` cases)
