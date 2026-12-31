# Requirement: Each event commits with its projection in one transaction

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0002: Each event commits with its projection in one transaction

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST commit each event and its projection in one transaction on the existing writer.
- `sc-ai` MUST rerun that transaction while `retry_conflict` returns true.

### Rationale

AI-12 and ANC-012. A reader then never sees an event without its projection or the reverse, and a write conflict is retried by the shared rule rather than by sc-ai code.

### Success Criteria

**Acceptance Criteria:**

- [ ] A SQLite test appends events concurrently to one session and observes a gapless per-session sequence with each projection matching its last event.
- [ ] A test that injects one write conflict observes the transaction rerun and both rows committed once.
