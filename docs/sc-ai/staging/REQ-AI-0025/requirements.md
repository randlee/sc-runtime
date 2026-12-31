# Requirement: AI routes accept only the app's own origin

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0025: AI routes accept only the app's own origin

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Every command route and the SSE tail route MUST reject a request whose `Origin` or `Host` header is not the app's own origin.

### Rationale

PRD section 7 (Security): the prototype is a loopback app with one local user, and a foreign page must not drive sessions or read events.

### Success Criteria

**Acceptance Criteria:**

- [ ] Requests to a command route and to the SSE tail route with a foreign `Origin`, and with a foreign `Host`, are rejected; the same requests with the app's own origin succeed.
