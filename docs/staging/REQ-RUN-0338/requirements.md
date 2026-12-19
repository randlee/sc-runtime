# Requirement: The generated OpenAPI document matches the wire

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0338: The generated OpenAPI document matches the wire

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The OpenAPI document of a generated project MUST declare the sc-command `Envelope`, including its failure shape, as the response of every operation route.
- The OpenAPI document of a generated project MUST declare a request type for every cron route.
- The OpenAPI document of a generated project MUST declare a response type for every cron route.
- A test of a generated project MUST validate the body of a real response from each route against the schema the OpenAPI document declares for that route.

### Rationale

Issue #435: the current document declares the bare payload while the daemon sends an `Envelope`, and cron routes declare `Value`. Every scaffolded project documents the wrong response shape.

### Success Criteria

**Acceptance Criteria:**

- [ ] The response-schema test covers each route of a project with `mcp`, `cron` and every `db` value.
- [ ] A route whose handler returns a different shape than its declared schema fails the test.
- [ ] `rg 'request_body = Value' crates/daemon/src` finds nothing.

### Related Documents

REQ-RUN-0203 and REQ-RUN-0342 are related records; they are listed here rather than under Related because they do not yet import.

**External References:**

- [docs/plans/phase-j/anchors.md](../../plans/phase-j/anchors.md) - ANC-003, ANC-026 (#435)