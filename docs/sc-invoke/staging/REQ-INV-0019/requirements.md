# Requirement: Unknown environment source failure

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0019: Unknown environment source failure

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When an existing job names an env source whose registration has been removed, sc-invoke MUST fail every run of that job with a typed error.
- Doctor MUST report each existing job whose named env source is no longer registered through the doctor registry.
- Each run failure caused by removal of an existing job's env source registration MUST reach CronApp::on_result.

**MUST NOT statements:**

- Failure of an existing job due to removal of its env source registration MUST NOT stop other jobs.

### Rationale

A removed source registration remains visible on each run and in diagnostics while other jobs continue. Doctor uses the open registry in sc-command defined by D5. D9 distinguishes this runtime failure from rejection of an unknown source at job registration.

### Success Criteria

**Acceptance Criteria:**

- [ ] Remove a registered source selected by an existing job, then invoke the job repeatedly and assert every invocation returns a typed error.
- [ ] Capture CronApp::on_result and assert each failed run reaches it.
- [ ] Run Doctor against that job and assert its findings report the unregistered source.
- [ ] Drive an unrelated valid job explicitly after the failing job and assert that it still runs.
