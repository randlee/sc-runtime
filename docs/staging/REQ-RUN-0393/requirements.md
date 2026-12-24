# Requirement: Generated daemon shuts down the script runtime

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-23  
**Last Updated:** 2026-12-23  
**Owner:** pyr  

---

## REQ-RUN-0393: Generated daemon shuts down the script runtime

**Status:** Proposed  

### Requirement Statement

Applies when the answers object sets `script_endpoints` to true.

**MUST statements:**

- The cleanup callback of the generated daemon MUST await the shutdown of the script runtime before it returns.

### Rationale

Owner ruling R14 (pyr, architect, 2026-12-23). `run_with_cleanup` awaits its cleanup callback after the listener is disposed and before the instance lock is released ([REQ-RT-0026](../../sc-runtime/staging/REQ-RT-0026/requirements.md)). The shutdown of the script runtime returns only after every Monty call has stopped and every Python worker process has been reaped (REQ-SCR-0014). Awaiting it in the callback means no script worker outlives the daemon, so a restarted daemon never meets an orphan worker.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `DaemonFixture` test, with no sleeps, starts a Python script endpoint call and observes that no script worker process remains after the fixture shuts down.

### Dependencies

**Related:**

- [REQ-RT-0026](../../sc-runtime/staging/REQ-RT-0026/requirements.md)
- REQ-SCR-0014
