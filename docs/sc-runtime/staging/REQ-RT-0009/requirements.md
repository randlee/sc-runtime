## REQ-RT-0009: `shutdown_on` stops `run()` from code

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- `DaemonBuilder::shutdown_on(token)`, which takes a `tokio_util::sync::CancellationToken`, MUST be callable in every builder state.
- When `token` is cancelled while `run` is serving, `run` MUST start the shutdown sequence ([REQ-RT-0005](requirements.md)).
- When `token` was cancelled before the listener was bound, `run` MUST start the shutdown sequence ([REQ-RT-0005](requirements.md)) right after the bind.

### Rationale

A desktop shell hosts the daemon in its own process and must stop it when the window closes ([ANC-013](../plans/phase-j/anchors.md)). A signal cannot do that: it stops every daemon in the process. One standard token is both the stop input and the token the MCP service already takes ([REQ-RT-0010](requirements.md)). The bound endpoint stays reported only by `on_bound` of `run_with_cleanup_and_bound` ([REQ-RT-0001](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test builds a daemon on a temporary root with `tcp:127.0.0.1:0`, calls `shutdown_on(token)` and `run_with_cleanup_and_bound`, waits for `on_bound` to send the endpoint on a oneshot channel, cancels `token`, and asserts `run` returns `Ok(())`.
- [ ] A test cancels `token` before `run` starts and asserts `run` returns `Ok(())`.
- [ ] Inspection of the public API of `crates/sc-runtime` finds `shutdown_on` as a public method of `DaemonBuilder` callable in every builder state.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md)
- [REQ-RT-0006](../REQ-RT-0006/requirements.md)
- [NFR-RT-0001](../../requirements.md)

---
