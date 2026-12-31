# Requirement: Decisions require the session's decision token

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0020: Decisions require the session's decision token

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `decide` MUST reject a call that does not carry the decision token of the approval's session.

### Rationale

PRD section 7 (Security) and D7.6: the token issued with the session snapshot, not the secrecy of i64 ids, guards decisions.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `decide` call with a missing or another session's token is rejected and nothing is forwarded to the backend.
