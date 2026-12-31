# Requirement: FixtureAdapter is test-only

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-31  
**Last Updated:** 2026-12-31  
**Owner:** sc-runtime maintainers  

---

## REQ-AI-0026: FixtureAdapter is test-only

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST compile `FixtureAdapter` only when the `test-util` feature is enabled.

### Rationale

D8 B-2 keeps the deterministic fixture out of production builds while letting tests and the review fixture drive the same operations (PRD section 2, Reviewer).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-ai` without `test-util` has no `FixtureAdapter` in the public API snapshot; with `test-util` it does.
