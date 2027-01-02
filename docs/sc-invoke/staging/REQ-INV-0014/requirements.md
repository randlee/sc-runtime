# Requirement: Session spawn environment

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-INV-0014: Session spawn environment

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `spawn_session` MUST reject a session launch whose working directory is omitted, is not an absolute path, or names a directory that does not exist.
- The session caller MUST resolve the environment for a session launch exactly once, with `EnvSources::resolve`, before calling `spawn_session`.

### Rationale

A long-running session uses the environment resolved when it starts; later source changes do not refresh that session. An explicit absolute working directory fixes the directory used for environment resolution.

### Success Criteria

**Acceptance Criteria:**

- [ ] Session launches with an omitted working directory, a relative working directory, or an absolute path to a missing directory are rejected.
- [ ] A session launched with an absolute working directory receives the environment the session caller resolved with `EnvSources::resolve` before calling `spawn_session`. A controlled source records one read; changing its supplied values after spawn and driving further session input causes no additional source read.
