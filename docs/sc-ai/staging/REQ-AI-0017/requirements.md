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
- The Codex adapter MUST cancel the Codex app-server through `sc-invoke` session mode.
- The Codex adapter MUST leave reaping of the Codex app-server to `sc-invoke` session mode.

### Rationale

AI-10, ANC-010 and ANC-018: `sc-invoke` owns the child's launch, cancellation and reaping, and `sc-ai` adds only the app-server protocol. Sessions are cancel-only (D9 B-5); one-shot invokes keep their deadline.

### Success Criteria

**Acceptance Criteria:**

- [ ] The Codex adapter source spawns no process except through `sc-invoke`, checked by a dependency-boundary lint and a test with a fake app-server child.
