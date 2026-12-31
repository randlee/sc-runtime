# Requirement: Backend failures have AI.* error codes

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0013: Backend failures have AI.* error codes

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST declare `AI.BACKEND_UNAVAILABLE`, `AI.MODEL_MISSING`, `AI.CODEX_UNAUTHENTICATED`, `AI.WORKSPACE_REFUSED`, `AI.OUTCOME_UNKNOWN`, `AI.BACKPRESSURE` and `AI.CONFLICT` with `error_codes!`.

**MUST NOT statements:**

- An sc-error/1 document returned by an sc-ai operation MUST NOT contain raw diagnostics.

### Rationale

PRD section 5 (Backend failures): failures reach the browser as sc-error/1 documents whose hint is the next action the UI shows; raw diagnostics stay in the daemon.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sc-ai error catalog lists the seven codes, each with a hint.
- [ ] A fixture backend failure with stderr text returns an sc-error/1 document that does not contain that text.
