# Requirement: SSE tail replays committed events after a cursor

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0024: SSE tail replays committed events after a cursor

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The SSE tail route MUST stream the session's committed events after the given cursor in the order `events_after` returns them.

**MUST NOT statements:**

- The SSE tail route MUST NOT be mounted other than as a project route.

### Rationale

ANC-021 and PRD section 7 make the SSE route the only HTTP-specific addition, built on `events_after`; as a project route it closes on drain and is not cut at the request deadline (spike run-phase-n.3).

### Success Criteria

**Acceptance Criteria:**

- [ ] Closing the SSE connection during text output and reconnecting with the last cursor shows each event exactly once and in order.
- [ ] The cherry-picked test `event_stream_outlives_request_deadline_and_ends_on_drain` passes.
