# Requirement: Codex tool activity becomes tool events

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0019: Codex tool activity becomes tool events

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The Codex adapter MUST emit a tool event for each tool activity that the Codex app-server reports.

### Rationale

AI-05 and the PRD Codex journey: an expandable tool card shows the operation, its status and bounded output.

### Success Criteria

**Acceptance Criteria:**

- [ ] A Codex protocol fixture reporting two tool calls yields two tool events, each with operation, status and bounded output.
