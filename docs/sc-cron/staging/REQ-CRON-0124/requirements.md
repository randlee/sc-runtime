# Requirement: Schedule working-directory runtime failure

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0124: Schedule working-directory runtime failure

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- MUST pass the run failure as a typed error to CronApp::on_result if a schedule's working directory is removed after registration.
- MUST log a run failure caused by removal of the schedule's working directory after registration if and only if a log receiver is supplied and the configured level is LogLevel::All or LogLevel::Errors, as specified by REQ-CRON-0110.

**MUST NOT statements:**

- MUST NOT stop other jobs because a schedule's working directory was removed after registration.

### Rationale

A directory can disappear after registration. The existing result callback remains the notification point for the affected run.

### Success Criteria

Register a schedule with an existing directory, remove that directory, then explicitly drive its run. Observe a typed failure delivered to the callback. With a recording log receiver, repeat the controlled run at LogLevel::All and LogLevel::Errors and observe the failure event; at LogLevel::Off observe no event. Explicitly drive another registered job and verify that the directory failure has not stopped it.
