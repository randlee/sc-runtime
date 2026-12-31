# Requirement: Backend adapters are keyed by an open BackendName

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0008: Backend adapters are keyed by an open BackendName

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `AdapterRegistry` MUST accept a backend adapter registered under any `BackendName` value.

### Rationale

D8 C-1 deletes the closed BackendKind enum, so an app can add a backend without changing sc-ai. Ollama and Codex are registered the same way as any consumer adapter.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test registers an adapter under a name that sc-ai does not ship and creates a session through a profile naming it.
