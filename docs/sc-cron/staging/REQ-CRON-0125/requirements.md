# Requirement: Schedule environment source scope

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0125: Schedule environment source scope

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Each schedule MUST carry a `scope` value of `repo` or `global`, set by the caller defining the schedule.
- For a schedule whose `scope` is `global`, `Cron::add` MUST reject a named environment source by returning the sc-invoke `InvalidSpec` code as `sc_error::Error`, allowing only the saved environment map.
- For a schedule whose `scope` is `repo` (defined with a working directory in a repository), environment source selection MUST permit dotenv and config sources even when a remote caller invokes the job.

### Rationale

Environment source access follows the scope chosen when the schedule is defined.

### Success Criteria

**Acceptance Criteria:**

- Define schedules with each scope and inspect the stored scope value.
- Add a global schedule with a saved map and no named source; add another with a named source and verify rejection returns the sc-invoke `InvalidSpec` code as `sc_error::Error`.
- Invoke a repo schedule remotely with each of dotenv and config selected and verify that source selection permits each.
