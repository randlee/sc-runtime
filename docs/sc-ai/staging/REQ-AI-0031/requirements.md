# Requirement: Host CLI overrides win over profile settings

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0031: Host CLI overrides win over profile settings

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When a host CLI override sets a profile setting, `sc-ai` MUST launch the child process with the override's value.

### Rationale

AI-13 and ANC-013: a profile's arguments and environment variables come from sc-config or from host CLI overrides, and overrides win. None is required (ANC-017).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a fake child, a profile configuring an argument and a host CLI override setting it differently launches the child with the override's value.
