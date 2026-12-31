# Requirement: sc-cron reports env source problems and delivers run failures

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0126: sc-cron reports env source problems and delivers run failures

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-cron MUST register a doctor check that lists each job whose env source is unregistered or whose cwd is missing.
- sc-cron MUST deliver each run failure to `CronApp::on_result`.

**MUST NOT statements:**

- A run failure of one job MUST NOT stop other jobs.

### Rationale

D5, D4.11, D4.12 and D13.2: these duties move here from REQ-INV-0019, which keeps only the typed error that sc-invoke returns. sc-cron already depends on sc-command, so it registers its own check; the doctor-cron track builds it after the doctor trait lands.

### Success Criteria

**Acceptance Criteria:**

- [ ] With one job naming a removed source and one whose cwd was deleted, the `doctor` operation lists both jobs.
- [ ] A captured `CronApp::on_result` receives each failed run.
- [ ] An unrelated valid job driven after the failing job still runs.
