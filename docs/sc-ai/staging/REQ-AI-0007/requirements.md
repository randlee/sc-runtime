# Requirement: events_after pages committed events after a cursor

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0007: events_after pages committed events after a cursor

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `events_after` MUST return the session's committed events whose sequence number is greater than the given cursor, in ascending sequence order.

### Rationale

ANC-021 makes replay one paged operation used by HTTP SSE and CLI `--follow`, so every surface replays the same committed events.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test commits events 1 to 5 and calls `events_after` with cursor 2; it receives events 3, 4 and 5 in order, across pages if paged.
