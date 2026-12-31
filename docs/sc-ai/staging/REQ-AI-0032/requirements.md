# Requirement: A profiles operation lists configured profiles and their capabilities

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0032: A profiles operation lists configured profiles and their capabilities

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide a `profiles` operation that returns each configured profile's profile id, backend name and static capabilities.
- The AI panel MUST build its profile selector from the `profiles` operation.
- The AI panel MUST build its run controls from the static capabilities that the `profiles` operation returns.

### Rationale

ANC-002 and D12 (3): profiles are discovered by the panel; D8 A-2 removed per-open capabilities, so Stop and approval support are static per profile.

### Success Criteria

**Acceptance Criteria:**

- [ ] `profiles` on a daemon with an Ollama and a Codex profile returns both with their capabilities.
- [ ] A Playwright test with a profile lacking approvals shows no approval controls for its sessions.
