# Requirement: Absent passthrough names are skipped

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0024: Absent passthrough names are skipped

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-invoke MUST skip each `env_passthrough` name that is absent from the daemon environment.

### Rationale

D13.5 and the invoke-env track: absent names are skipped, not an error, so a job can name an optional variable.

### Success Criteria

**Acceptance Criteria:**

- [ ] A job naming one present and one absent variable runs, and the child sees the present variable and not the absent one.
