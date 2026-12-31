# Requirement: Approvals resolve through the matching native request

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0021: Approvals resolve through the matching native request

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The Codex adapter MUST forward a decision only to the native request of the approval it decides.
- `sc-ai` MUST forward at most one decision for each approval.

### Rationale

AI-06 and ANC-006 offer one-time choices; two tabs responding at once or a stale decision must not reach the backend twice or reach another request.

### Success Criteria

**Acceptance Criteria:**

- [ ] The fixture exercises approve, decline, a stale decision, a refresh while pending and two tabs deciding at once; the fake app-server receives exactly one decision, on the matching request id.
