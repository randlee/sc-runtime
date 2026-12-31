# Requirement: Saved schedule environment data

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CRON-0122: Saved schedule environment data

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- MUST retain each job's cwd, selected source name and complete environment map (as JobEnv) in its saved definition.
- MUST apply `serde(default)` to the `source` and `env` fields of NewSchedule and Schedule.
- MUST expose environment map names only, with no map values, in JobEnv Debug output and schedule list/get output.

### Rationale

Saved jobs carry the environment choices needed for later runs. Defaults preserve compatibility with serialized schedules that omit the new fields. Name-only inspection avoids disclosing saved values.

### Success Criteria

- A saved job round-trip preserves its cwd, source name and every environment map value.
- Deserialization accepts NewSchedule and Schedule input omitting source and env, applying their defaults.
- With a distinctive saved value, Debug, list and get display its name without displaying that value.
