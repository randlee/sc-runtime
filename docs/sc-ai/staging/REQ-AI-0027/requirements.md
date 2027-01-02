# Requirement: Native ids and raw payloads stay in the daemon

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0027: Native ids and raw payloads stay in the daemon

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

- A public event MUST NOT contain a native id.
- A public event MUST NOT contain a raw protocol payload.

### Rationale

PRD section 7 (Session and events): native ids and raw protocol payloads stay private to the daemon; D8 A-3 keeps the run and approval views only to hide them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Codex protocol fixture run's `events_after` output and session snapshot contain none of the fixture's native thread, turn or request ids.
