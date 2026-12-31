# Requirement: Sessions stay bound to a configured profile

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0014: Sessions stay bound to a configured profile

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `create` MUST reject a request that names anything other than a configured profile id.
- `sc-ai` MUST run every turn of a session with the backend and workspace of the profile chosen at `create`.

### Rationale

AI-02 and ANC-002; the browser selects configured profile ids only (PRD section 3), and changing profile or workspace takes a new session.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `create` request carrying a raw path or an unconfigured backend name is rejected.
- [ ] Both session types, reloaded and reopened, keep their backend and workspace.
