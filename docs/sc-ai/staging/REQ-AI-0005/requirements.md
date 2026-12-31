# Requirement: Accepted user input is persisted before dispatch

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0005: Accepted user input is persisted before dispatch

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST commit an accepted user message before dispatching it to the backend.

### Rationale

AI-03 and ANC-003. A crash after dispatch can then never lose the message the backend already received; the plan's proven append pattern dispatches only after commit.

### Success Criteria

**Acceptance Criteria:**

- [ ] A fixture adapter that records the store state at dispatch observes the user message already committed.
