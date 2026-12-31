# Requirement: Codex turns continue the same native thread

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0018: Codex turns continue the same native thread

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The Codex adapter MUST send every turn after the first of a session to the native thread that served its first turn.

### Rationale

AI-05 and ANC-005: a later turn resumes the same native history while the browser sees a stable sc-ai session id.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Codex protocol fixture observes one thread id across two turns of a session.
- [ ] A live run in the fixture workspace resumes the same native history on its second turn.
