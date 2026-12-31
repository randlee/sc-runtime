# Requirement: Clean shutdown closes streams and reaps the Codex child

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0029: Clean shutdown closes streams and reaps the Codex child

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- On clean shutdown, `sc-ai` MUST close every open SSE tail route stream.
- On clean shutdown, the Codex child process MUST be reaped by `sc-invoke` within its grace period.

### Rationale

AI-10 and ANC-010: readers close, the child is reaped, and the saved transcript remains readable after restart.

### Success Criteria

**Acceptance Criteria:**

- [ ] Shutting down during an idle stream and during active fixture work closes the readers, reaps the child within the grace period and leaves a transcript readable after restart.
