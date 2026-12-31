# Requirement: A project generated without ai has no sc-ai or Nuxt UI dependency

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0716: A project generated without ai has no sc-ai or Nuxt UI dependency

**Status:** Proposed

### Requirement Statement

**MUST NOT statements:**

- A generated project with the `ai` option false MUST NOT list `sc-ai` in its Cargo.lock.
- A generated project with the `ai` option false MUST NOT list Nuxt UI in its npm lock file.
- A generated project with the `ai` option false MUST NOT list a chat UI package in its npm lock file.
- A generated project with the `ai` option false MUST NOT contain an AI type.

### Rationale

ANC-001, ANC-016, AI-01 and D8 C-3: AI is a generation-time option that adds nothing significant when not selected; the only allowed additions are the shared types of PRD section 7. D12 (2) and (19): every AI type lives in sc-ai, so an app built without ai has none.

### Success Criteria

**Acceptance Criteria:**

- [ ] Template CI generates the fixture with `ai` false and finds no `sc-ai` package in Cargo.lock and no `@nuxt/ui` in the npm lock file.
- [ ] The generated sources with `ai` false reference no `sc_ai` path.
