# Requirement: `run` rejects a relative `DaemonConfig.ui_dir` before binding

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0031: `run` rejects a relative `DaemonConfig.ui_dir` before binding

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.ui_dir` is a relative path, `run` MUST return `RuntimeErrorKind::UiDirRelative` with code `RUNTIME.UI_DIR_RELATIVE` in start-up step 1, before the instance lock is taken.

### Rationale

Plan P5 (docs/plans/phase-j/plan.md) rejects a relative `ui_dir` at startup, and P6 has the composition root resolve it to an absolute path once, so a relative path reaching `sc-runtime` is a configuration error. Rejecting it before binding means no request is ever served from a directory that depends on the process's working directory. The architect moved this rejection out of [REQ-RT-0013](../REQ-RT-0013/requirements.md), which serves the UI and can then assume `ui_dir` is absolute; the error type it returns is [REQ-RT-0007](../REQ-RT-0007/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test sets `DaemonConfig.ui_dir` to a relative path, calls `run`, asserts that `kind()` is `RuntimeErrorKind::UiDirRelative` and `code()` is `RUNTIME.UI_DIR_RELATIVE`, and asserts that `daemon.lock` was not locked, the stores closure was never called and no listener was bound.

### Dependencies

**Related:**

- [REQ-RT-0007](../REQ-RT-0007/requirements.md) `RuntimeError` and its `RuntimeErrorKind` table.
- [REQ-RT-0013](../REQ-RT-0013/requirements.md) serving the UI from an absolute `ui_dir`.

### Related Documents

Plan items P5 and P6 in [the phase-j plan](../../../plans/phase-j/plan.md).