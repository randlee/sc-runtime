# Requirement: Schedule source registration validation

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0123: Schedule source registration validation

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When a schedule specifies a source name not registered in EnvSources, Cron::add MUST reject the schedule by returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.

### Rationale

Rejecting an unknown source at registration detects invalid schedule configuration before execution. Runtime failure after a source loses registration is governed by REQ-INV-0019.

### Success Criteria

- Adding a schedule that names an unregistered environment source returns the sc-invoke `InvalidSpec` code as `sc_error::Error`.
