# Requirement: `DaemonFixture` shutdown

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0029: `DaemonFixture` shutdown

**Status:** Active  

### Requirement Statement

**MUST statements:**

- A `DaemonFixture` MUST stop its daemon by cancelling the `CancellationToken` it passed to `DaemonBuilder::shutdown_on`.
- Dropping a `DaemonFixture` MUST stop its daemon.
- The operation that stops a `DaemonFixture` MUST return only after its daemon is fully stopped.

**MUST NOT statements:**

- A `DaemonFixture` MUST NOT send a signal to stop its daemon.

### Rationale

Cancelling the token given to `DaemonBuilder::shutdown_on` ([REQ-RT-0009](../REQ-RT-0009/requirements.md)) runs the same shutdown sequence a signal starts (stop accepting, drain in-flight requests, close the listener, remove the socket file, release the lock: [REQ-RT-0005](../REQ-RT-0005/requirements.md)). A signal would stop every fixture in the test binary. Returning only after the listener is closed lets a test check the stop without polling. Split from [REQ-RT-0006](../REQ-RT-0006/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test stops a fixture (by drop, or by the explicit shutdown if one exists) and asserts, immediately and without polling, that connecting to its former endpoint fails and, for a Unix domain socket endpoint, that the socket file no longer exists.
- [ ] A test stops one of two live fixtures and asserts the other still answers a request, showing the stop trigger is per fixture and not a process signal.

### Dependencies

**Related:**

- [REQ-RT-0006](../REQ-RT-0006/requirements.md)
- [REQ-RT-0009](../REQ-RT-0009/requirements.md)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0001](../REQ-RT-0001/requirements.md)

### Implementation Notes

The stop operation is drop, or an explicit async `shutdown()` if the contract sprint adds one.

Phase C amendment (bound endpoint): the existing transport/runtime binds port zero once and reports the actual bound endpoint while retaining its listener. Cleanup fixtures preserve that continuous ownership and public endpoint accessor; reserve/drop/rebind is forbidden, as are retry/sleep/timeout workarounds for the port race. Add ready-state `run_with_cleanup_and_bound(on_bound,cleanup)` for production real-signal child tests: one callback after successful bind reports the actual Endpoint while the listener remains owned; no callback on pre-bind failure. The recipient confirms health before signaling. Ordinary run/run_with_cleanup delegate with a no-op callback; existing error/cleanup/ownership order remains. This extends [REQ-RT-0001](../REQ-RT-0001/requirements.md)'s public ready-state surface without a transport API change; the fixture stops its daemon by cancelling the token it passed to `DaemonBuilder::shutdown_on`, and that token stays inside the fixture.