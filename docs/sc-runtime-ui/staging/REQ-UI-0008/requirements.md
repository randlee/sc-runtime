# Requirement: The AI panel shows useful errors and fits a narrow viewport

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0008: The AI panel shows useful errors and fits a narrow viewport

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When an sc-ai operation fails, the AI panel MUST show the hint of the returned sc-error/1 document.
- At a narrow desktop width, every panel control MUST remain reachable.
- At a mobile-width viewport, every panel control MUST remain reachable.

### Rationale

AI-11 and PRD section 5 (Backend failures, Layout, Accessibility): each code's hint is the next action the UI shows, and narrow desktop and mobile-width layouts are verified; on a narrow window the session list may open separately.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Playwright test with a fixture backend failure shows the error's hint.
- [ ] Playwright tests at a narrow desktop width and at a mobile-width viewport reach every panel control.
