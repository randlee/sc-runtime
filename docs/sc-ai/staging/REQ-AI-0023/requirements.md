# Requirement: An unknown outcome blocks further turns

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0023: An unknown outcome blocks further turns

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `send` MUST reject a message for a session that has a run with an unknown outcome.

### Rationale

PRD section 4 (Unknown outcome): the session's further turns wait until the run is reconciled, while the transcript stays readable and the user can start a separate session.

### Success Criteria

**Acceptance Criteria:**

- [ ] After a fixture restart leaves an unknown outcome, `send` on that session is rejected while `events_after` still returns its transcript and `create` still opens a new session.
