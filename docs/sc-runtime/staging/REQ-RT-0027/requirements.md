## REQ-RT-0027: Drain bound and request timeouts

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- When a handler runs longer than `sc_transport::HANDLER_TIMEOUT`, the router MUST answer its request with status 503 and a failure envelope whose `error` has code `RUNTIME.REQUEST_TIMEOUT` and class `UNAVAILABLE`.
- When the drain bound expires before an in-flight handler finishes, `run` MUST answer its request with status 503 and a failure envelope whose `error` has code `RUNTIME.DRAIN_TIMEOUT` and class `UNAVAILABLE`.
- When the drain bound expires, `run` MUST continue the shutdown sequence.

**MUST NOT statements:**

- After a timeout answers a request, `run` MUST NOT send any later response for that request.

### Rationale

A handler that never finishes must not hold a request open forever or stop the daemon from shutting down. In both cases the handler future is dropped. The 30-second request-handler timeout and the 30-second drain bound, and their wire outcomes, are existing runtime behaviour; Phase B observability reports them but does not change them. The request-handler timeout is `sc_transport::HANDLER_TIMEOUT` (30 seconds, [REQ-TRN-0007](../../../sc-transport/requirements.md)), so clients set their request timeout from the same published value (owner ruling, 2026-12-20). Both codes are declared in the `error_codes!` invocation of `RuntimeError` with class `UNAVAILABLE`, which the class-to-status table maps to 503 ([REQ-RT-0007](../REQ-RT-0007/requirements.md); phase-m decision D13). After drain expiry a signal-initiated `run()` still returns `Ok(())` ([REQ-RT-0025](../REQ-RT-0025/requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] An in-process coordinated test uses a route that blocks on a signal the test controls and a virtual clock advanced past 30 seconds. It proves the handler gets the 503 `RUNTIME.REQUEST_TIMEOUT` envelope and no later terminal response is emitted for that request.
- [ ] A separate coordinated shutdown test uses a route that blocks on a signal the test controls and a virtual clock advanced past the 30-second drain. It proves the handler gets the 503 `RUNTIME.DRAIN_TIMEOUT` envelope.
- [ ] A real-I/O test drives drain expiry by a test signal and proves endpoint and instance-lock cleanup complete and `run()` returns `Ok(())`.

### Dependencies

**Related:**

- [REQ-RT-0023](../REQ-RT-0023/requirements.md)
- [REQ-RT-0025](../REQ-RT-0025/requirements.md)
- [REQ-RT-0010](../REQ-RT-0010/requirements.md)

---
