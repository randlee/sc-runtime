# Requirement: Malformed input returns an `INPUT.INVALID` envelope on REST and MCP

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0352: Malformed input returns an `INPUT.INVALID` envelope on REST and MCP

**Status:** Active  

### Requirement Statement

This is a property of a project generated from `template/`. Split from REQ-RUN-0203 item 8 (amended 2026-12-19, phase-j, P19) on 2026-12-19. The message text MAY differ between surfaces.

**MUST statements:**

- On REST, `sc-runtime` MUST answer malformed input with a failure envelope whose `error` has the (`kind`, `code`) pair (`invalid_input`, `INPUT.INVALID`).
- The MCP adapter of `sc-runtime-ui` MUST turn malformed input into a failure envelope whose `error` has the (`kind`, `code`) pair (`invalid_input`, `INPUT.INVALID`).

**MUST NOT statements:**

- For malformed input, the `kind` and `code` of the failure envelope MUST NOT differ between REST and the MCP adapter of `sc-runtime-ui`.

### Rationale

Without this mapping, a body that does not deserialise reaches the caller as a framework rejection, not an envelope, so an agent would lose its one error-handling path (plan P19: "Malformed input still returns an envelope"). Kind and code are the contract an agent branches on; the message is for people and comes from each framework's rejection text.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test posts a body that does not deserialise into the request type of an operation route and asserts the response body is a failure envelope with kind `invalid_input` and code `INPUT.INVALID`.
- [ ] A test of the MCP adapter of `sc-runtime-ui` feeds it a tool call whose arguments do not deserialise and asserts it yields a failure envelope with kind `invalid_input` and code `INPUT.INVALID`.

### Dependencies

**Related:**

- REQ-RUN-0203
- REQ-RUN-0350

### Related Documents

docs/plans/phase-j/plan.md, decision P19, describes the REST middleware and the MCP adapter mapping.
