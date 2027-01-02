# Requirement: Backend failures have AI.* error codes

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-31
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0013: Backend failures have AI.* error codes

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST declare every code in the `AI error catalog` with `error_codes!`.

**MUST NOT statements:**

- An sc-error/1 document returned by an sc-ai operation MUST NOT contain raw diagnostics.

### Rationale

PRD section 5 (Backend failures): failures reach the browser as sc-error/1 documents whose hint is the next action the UI shows; raw diagnostics stay in the daemon.

Amendment 0.2.0 (2027-01-01): adds `AI.CLAUDE_UNAUTHENTICATED`, the typed AI error REQ-AI-0040 requires when `claude auth status` reports not signed in, per phase-o architect decision D5 (pyr).

Amendment 0.3.0 (2027-01-01): adds `AI.BACKEND_VERSION_UNSUPPORTED`, the typed AI error REQ-AI-0041 requires when a CLI version is below the adapter's declared minimum or is missing or unparseable, per owner-approved phase-o decision D45.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sc-ai error catalog lists the nine codes, each with a hint.
- [ ] A fixture backend failure with stderr text returns an sc-error/1 document that does not contain that text.
