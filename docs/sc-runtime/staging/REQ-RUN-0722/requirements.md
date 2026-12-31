# Requirement: Generated cron result handling has a failure branch

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-RUN-0722: Generated cron result handling has a failure branch

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The generated daemon's `CronApp::on_result` MUST contain a failure branch for the consumer to edit.

### Rationale

D4.11: env-source and job failures reach the existing `CronApp::on_result`, the notification point, where the consumer adds agent notification.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated project test runs a failing cron job and observes the failure branch of `CronApp::on_result` executed.
