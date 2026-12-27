## REQ-RT-0026: Application cleanup callback of run_with_cleanup

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- `run_with_cleanup` MUST await its cleanup callback after the listener is disposed and before the instance lock is released.
- When startup fails after the instance lock is taken, `run_with_cleanup` MUST await its cleanup callback before it returns.
- While the cleanup callback runs, every store that opened successfully MUST still be open.
- When a startup or serve error occurred, `run_with_cleanup` MUST return that error unchanged after the cleanup callback.

### Rationale

Applications must flush and close their own resources while the stores they use still exist and before another daemon can take the instance. The cleanup callback is infallible, so it cannot replace the primary error. `run` behaves as `run_with_cleanup` with an empty callback. The startup closure and the awaiting of the run future are covered by [REQ-RT-0034](../REQ-RT-0034/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `run_with_cleanup` with a callback that records whether the listener is disposed, the stores are open and the instance lock is held, and asserts disposed, open and held.
- [ ] A test makes startup fail after the lock is taken and asserts the callback ran and `run_with_cleanup` returned the original startup error.
- [ ] A test makes serving fail and asserts `run_with_cleanup` returns the original serve error after the callback ran.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0025](../REQ-RT-0025/requirements.md)
- [REQ-RT-0034](../REQ-RT-0034/requirements.md)

---
