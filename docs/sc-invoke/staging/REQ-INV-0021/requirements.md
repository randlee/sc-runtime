# Requirement: Conditional environment-source dispatch

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0021: Conditional environment-source dispatch

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The invoker MUST call the synchronous `EnvSource::source` through `spawn_blocking` only when an environment source is selected.
- When no environment source is selected and both `env_passthrough` and the saved job map are empty, `EnvSources::resolve` MUST return `Cow::Borrowed` referencing the caller environment.

### Rationale

An environment source may block. Conditional dispatch and borrowing preserve the empty-map fast path. The named source supplies the callback; no EnvCallback or CronWithEnvironment abstraction is introduced.

### Success Criteria

**Acceptance Criteria:**

- [ ] A selected source is called through the blocking-task dispatcher.
- [ ] With no selected source and empty passthrough and saved map, resolution returns `Cow::Borrowed` referencing the caller environment.
