# Requirement: Generated AI profiles come from sc-config with CLI overrides

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RUN-0724: Generated AI profiles come from sc-config with CLI overrides

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The generated daemon MUST read the AI profile section through sc-config.
- The generated daemon MUST apply each host CLI override in place of the configured value of the profile setting it names.

### Rationale

AI-13, ANC-013 and D12 (21); REQ-AI-0031 is the sc-ai side of overrides. Refusing `ai` with `db = none` (ANC-020) is already REQ-RUN-0718.

### Success Criteria

**Acceptance Criteria:**

- [ ] A generated project test loads a profile from configuration and, with a host CLI override, observes the override's value at child launch.
