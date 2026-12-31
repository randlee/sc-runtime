# Requirement: Session commands are sc-command operations

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-AI-0003: Session commands are sc-command operations

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- `sc-ai` MUST provide `create` as an `sc-command` operation.
- `sc-ai` MUST provide `send` as an `sc-command` operation.
- `sc-ai` MUST provide `stop` as an `sc-command` operation.
- `sc-ai` MUST provide `decide` as an `sc-command` operation.

### Rationale

AI-03 and ANC-003 make the session commands sc-command operations so they are available on HTTP, the CLI and MCP. The replay operation `events_after` is REQ-AI-0030.

### Success Criteria

**Acceptance Criteria:**

- [ ] The operation registry of a daemon built with sc-ai lists the four operations, and each is callable over HTTP, the CLI and MCP.
