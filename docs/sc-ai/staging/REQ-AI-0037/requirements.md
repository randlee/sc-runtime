# Requirement: sc-ai native session ids carry their start time

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2027-01-01
**Last Updated:** 2027-01-01
**Owner:** sc-runtime maintainers

---

## REQ-AI-0037: sc-ai native session ids carry their start time

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- When `sc-ai` starts a new Claude or pi_agent_rust session, it MUST set the native session id to a UUID built from the 16 bytes of a newly generated ULID.
- When `sc-ai` resumes a session, it MUST use the native session id stored on that session.
- `sc-ai` MUST use the ULID-based native session id for a new Codex session only if the Codex app-server accepts a client-chosen thread id.

### Rationale

ANC-003 (owner, 2027-01-01): a UUID made from a ULID's bytes carries the 48-bit timestamp of when the session started. A resumed session keeps its stored id. If a backend rejects a raw cast, the design may set the UUID version and variant bits, which keeps the timestamp.

### Success Criteria

**Acceptance Criteria:**

- [ ] A new Claude session and a new pi_agent_rust session each store a `native_ref` whose 16 bytes decode as a ULID with a timestamp equal to the session start time.
- [ ] Resuming a stored session passes the stored `native_ref` to the backend unchanged.
- [ ] For Codex, a new session uses a ULID-based id when the app-server accepts a client-chosen thread id, and the app-server's own id otherwise.
