# Requirement: sc-ai doctor check reports backend reachability

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0034: sc-ai doctor check reports backend reachability

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST register a doctor check that reports each profile's backend as reachable or not reachable.

### Rationale

D5 and D12 (23): sc-ai registers its own doctor checks through the public registry.

### Success Criteria

**Acceptance Criteria:**

- [ ] With one fixture backend up and one down, the `doctor` operation reports the first reachable and the second not reachable.
