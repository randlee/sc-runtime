# Requirement: events_after is an sc-command operation

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0030: events_after is an sc-command operation

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide `events_after` as an `sc-command` operation.

### Rationale

ANC-021 makes event replay one paged sc-command operation; HTTP adds an SSE tail and CLI `--follow` polls the operation. Its paging contract is REQ-AI-0007.

### Success Criteria

**Acceptance Criteria:**

- [ ] The operation registry of a daemon built with sc-ai lists `events_after`, and it is callable over HTTP, the CLI and MCP.
