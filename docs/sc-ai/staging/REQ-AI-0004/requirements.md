# Requirement: Create and send are idempotent by request id

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0004: Create and send are idempotent by request id

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- A `create` or `send` call that repeats an earlier request id with the same payload, where a `create` request id is unique across all sessions and a `send` request id is unique within its session (keyed by session id and request id), MUST return the earlier result without creating a second session, message or dispatch.
- A `create` or `send` call that repeats an earlier request id with a different payload MUST fail with `AI.CONFLICT`.

### Rationale

AI-03; D7.2 and the D8 decline of B-5 extend the rule to `create`, so a retried create after a dropped response does not make a second session.

### Success Criteria

**Acceptance Criteria:**

- [ ] Dropping the accepted HTTP response of `send` and resubmitting with the same request id yields one user message and one dispatch; the same test passes through the CLI operation.
- [ ] Resubmitting `create` with the same request id yields one session.
- [ ] Reusing a request id with a different payload returns `AI.CONFLICT`.
