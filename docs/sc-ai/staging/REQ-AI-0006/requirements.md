# Requirement: Turns within a session are serialized

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0006: Turns within a session are serialized

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A `send` call for a session that has an active run MUST fail with `AI.CONFLICT`.
- A `send` call that would start a second active run for the Codex profile MUST fail with `AI.CONFLICT`.

### Rationale

AI-03 serializes turns within a session, and D7.9 gives a session at most one active run. The client keeps its draft when this conflict is returned (PRD AI-03 evidence). PRD section 3 also defaults to one active run across the Codex profile (D12 (9)).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a fixture run active, a second `send` with a different message returns `AI.CONFLICT` and no second run starts.
- [ ] With a run active in one Codex session, a `send` in a second Codex session returns `AI.CONFLICT`.
