# Requirement: Ollama turns send completed history

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0015: Ollama turns send completed history

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The Ollama adapter MUST send the completed history and the current message to the native chat endpoint for each turn.

### Rationale

AI-04 and PRD section 7 (Ollama): the extension owns the visible conversation and decides which history is replayed, so an interrupted answer is left out of later model context.

### Success Criteria

**Acceptance Criteria:**

- [ ] A fixture Ollama server records each request; after a completed turn and an interrupted turn, the next request carries the completed turns and the current message but not the interrupted answer.
