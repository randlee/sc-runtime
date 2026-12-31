# Requirement: The AI panel stays operable while streaming

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-UI-0007: The AI panel stays operable while streaming

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Every panel control MUST be operable from the keyboard.
- While the reader is scrolled away from the latest message, the AI panel MUST show Jump to latest.

**MUST NOT statements:**

- While the reader is scrolled away from the latest message, streamed content MUST NOT change the reader's scroll position.
- Streamed content MUST NOT move keyboard focus.

### Rationale

AI-11 and ANC-011, with PRD section 5 (Scroll, Accessibility): the panel follows output only while the reader is at the latest message and never takes focus from the composer or a decision button.

### Success Criteria

**Acceptance Criteria:**

- [ ] Playwright checks reach and activate every panel control by keyboard, scroll up during fixture streaming and observe an unchanged scroll position with Jump to latest shown, and observe keyboard focus unchanged while text streams.
