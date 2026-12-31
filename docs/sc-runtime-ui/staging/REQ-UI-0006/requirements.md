# Requirement: Panel reconnect replays events exactly once

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0006: Panel reconnect replays events exactly once

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- After the SSE connection reconnects, the AI panel MUST show each committed event of the session exactly once and in sequence order.
- After the SSE connection reconnects, the AI panel MUST show the run state and every pending approval of the session.

### Rationale

AI-08 and ANC-008: reconnect restores the same run and its pending approvals with no missing or duplicate text. D12 (16).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Playwright test closes the SSE connection during text output and again with an approval pending; after reconnect the transcript matches the transcript of the same session opened in a fresh tab.
