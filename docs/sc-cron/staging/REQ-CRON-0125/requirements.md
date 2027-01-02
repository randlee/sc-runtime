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

- For a schedule whose canonicalized working directory is outside any git work tree, `Cron::add` MUST reject a named dotenv or config source by returning the sc-invoke `InvalidSpec` code as `sc_error::Error`.
- For a schedule whose canonicalized working directory is inside a git work tree, environment source selection MUST permit a named dotenv or config source, including when a remote caller invokes the job.
- A schedule with no named environment source MUST use its saved environment map.

### Rationale

A schedule's environment source scope is derived from where its working directory resolves, never set by the caller, so the schedule has no scope field. A schedule outside any git work tree may use only its saved environment map; the `map` selector means no named source.

### Success Criteria

**Acceptance Criteria:**

- Add a schedule whose working directory resolves outside any git work tree with a named dotenv source, and another with a named config source; verify each returns the sc-invoke `InvalidSpec` code as `sc_error::Error`.
- Add a schedule whose working directory resolves inside a git work tree, invoke it remotely with each of dotenv and config selected, and verify that source selection permits each.
- Run a schedule with no named source (or the `map` selector) and verify the job receives its saved environment map.
