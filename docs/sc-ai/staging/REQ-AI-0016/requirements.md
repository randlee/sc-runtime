# Requirement: Stop interrupts the active run and keeps its text

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0016: Stop interrupts the active run and keeps its text

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `stop` MUST interrupt the active run of the session it names.

**MUST NOT statements:**

- `stop` MUST NOT discard assistant text that the run has already committed.

### Rationale

AI-07 and ANC-007; D7.9 makes `stop` take the session id because a session has at most one active run. The partial answer stays visible as interrupted (PRD section 4).

### Success Criteria

**Acceptance Criteria:**

- [ ] With the fixture adapter, `stop` during streaming ends the run as interrupted and the committed text remains in `events_after` output.
- [ ] A live Ollama smoke run keeps the partial response after Stop.
- [ ] A repeated `stop` on the same run leaves one interrupted run and no error beyond the first stop's result.
- [ ] A `stop` racing the run's completion leaves the run in exactly one terminal state with its text kept.
