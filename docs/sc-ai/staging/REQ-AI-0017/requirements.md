# Requirement: Codex runs through sc-invoke session mode

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0017: Codex runs through sc-invoke session mode

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The Codex adapter MUST launch the Codex app-server through `sc-invoke` session mode.

### Rationale

AI-10, ANC-010 and ANC-018: `sc-invoke` owns launch, deadline, cancellation and reaping; `sc-ai` adds only the app-server protocol.

### Success Criteria

**Acceptance Criteria:**

- [ ] The Codex adapter source spawns no process except through `sc-invoke`, checked by a dependency-boundary lint and a test with a fake app-server child.
