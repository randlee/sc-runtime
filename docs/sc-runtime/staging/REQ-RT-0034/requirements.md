## REQ-RT-0034: Startup closures and awaiting the run future

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- `run_with_cleanup` MUST drop every startup closure it has not called before it calls the cleanup callback.
- Callers of a terminal run method MUST await the run future to completion.

### Rationale

A startup closure that was never called can hold resources the cleanup callback needs to release, so it is dropped first. Dropping the run future or panicking cannot perform asynchronous cleanup, so the shutdown sequence and the cleanup callback ([REQ-RT-0026](../REQ-RT-0026/requirements.md)) run only when the caller awaits the future to completion.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test makes startup fail before the routes closure is called, passes a routes closure that owns a value whose `Drop` records an event, and asserts that event is recorded before the cleanup callback starts.
- [ ] Inspection of the rustdoc of `run`, `run_with_cleanup` and `run_with_cleanup_and_bound` finds the statement that callers must await the returned future to completion.
- [ ] Inspection of the generated project's `daemon/src/main.rs` finds the terminal run method awaited to completion.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0026](../REQ-RT-0026/requirements.md)

---
