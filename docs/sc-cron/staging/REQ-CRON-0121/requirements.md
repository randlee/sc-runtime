# Requirement: Schedule working-directory registration

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0121: Schedule working-directory registration

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `Cron::add` MUST reject a schedule whose supplied `cwd` is a relative path by returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.
- `Cron::add` MUST reject a schedule whose supplied `cwd` names a folder that does not exist at registration by returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.

### Rationale

- Validate a supplied working directory before registering the schedule. This record does not require a working directory for map-only one-shot schedules; session requirements are separate.

### Success Criteria

**Acceptance Criteria:**

- Registration rejects a relative working-directory path even when the folder exists, returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.
- Registration rejects an absolute working-directory path naming a missing folder, returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.
