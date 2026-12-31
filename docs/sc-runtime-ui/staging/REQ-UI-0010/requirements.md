# Requirement: Composer IME and panel announcements

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0010: Composer IME and panel announcements

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The AI panel MUST announce run state changes to screen readers.
- The AI panel MUST announce approval availability to screen readers.

**MUST NOT statements:**

- The composer MUST NOT send a message during an IME composition.
- The AI panel MUST NOT announce streamed text to screen readers.

### Rationale

AI-11, PRD section 5 (Composer, Accessibility) and D12 (15). Visible focus and accessible names are REQ-UI-0011.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Playwright test with composition events presses Enter during IME composition and observes no send.
- [ ] A live-region check observes run state and approval announcements and none for streamed text.
