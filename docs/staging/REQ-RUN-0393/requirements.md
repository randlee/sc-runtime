# Requirement: Generated daemon awaits MontyRunner::shutdown

**Status:** Proposed  
**Version:** 0.4.0  
**Created:** 2026-12-23  
**Last Updated:** 2026-12-24  
**Owner:** pyr  

---

## REQ-RUN-0393: Generated daemon awaits `MontyRunner::shutdown`

**Status:** Proposed  

### Requirement Statement

Applies when the answers object sets `script_endpoints` to true.

**MUST statements:**

- The cleanup callback of the generated daemon MUST await the shutdown of the generated `service` crate before it returns.

### Rationale

Owner ruling R14 (pyr, architect, 2026-12-23). `run_with_cleanup` awaits its cleanup callback after the listener is disposed and before the instance lock is released ([REQ-RT-0026](../../sc-runtime/staging/REQ-RT-0026/requirements.md)). `MontyRunner::shutdown` returns only after every Monty call has stopped (REQ-SCR-0014), so awaiting it in the callback means no Monty call outlives the daemon. Amended 2026-12-24 by architect ruling (pyr, 2026-12-24) under the owner's principle (Rand, 2026-12-24: "you don't need to write wrappers for everything. you act like this is a plug-in." and "the more code you write, the more restrictions you add and the less flexable/usable the resulting product is."): the record was briefly deprecated and is restored for Monty only. Python runs embedded on threads that end with the process, and `PythonRunner` has no shutdown API (owner recut 3). Amended 2026-12-24 (architect ruling pyr, plan gate run-phase-l.32): the generated `service` crate holds `MontyRunner` and `PythonRunner` (ADR-RUN-0034 point 7), so the daemon awaits the shutdown of `service`, which awaits `MontyRunner::shutdown`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `DaemonFixture` test, with no sleeps, starts a Monty script endpoint call held at a host function, shuts the fixture down, and observes that the Monty call has stopped before the fixture's shutdown returns.

### Dependencies

**Related:**

- [REQ-RT-0026](../../sc-runtime/staging/REQ-RT-0026/requirements.md)
- REQ-SCR-0014
