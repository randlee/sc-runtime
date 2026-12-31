# Requirement: Unknown environment source failure

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0019: Unknown environment source failure

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When an existing job names an env source whose registration has been removed, sc-invoke MUST fail every run of that job with a typed error.

### Rationale

A removed source registration remains visible on each run as a typed error. D9 distinguishes this runtime failure from rejection of an unknown source at job registration. D13.2 moves the doctor report, the delivery of run failures to CronApp::on_result and the isolation of other jobs to REQ-CRON-0126, because they are sc-cron duties.

### Success Criteria

**Acceptance Criteria:**

- [ ] Remove a registered source selected by an existing job, then invoke the job repeatedly and assert every invocation returns a typed error.
