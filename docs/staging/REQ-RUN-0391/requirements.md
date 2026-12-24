# Requirement: Options contract: the schema states the `mcp_app` conditional requirements

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-23  
**Last Updated:** 2026-12-23  
**Owner:** pyr  

---

## REQ-RUN-0391: Options contract: the schema states the `mcp_app` conditional requirements

**Status:** Active  

### Requirement Statement

Split from [REQ-RUN-0365](../REQ-RUN-0365/requirements.md) on 2026-12-23
(phase-l, architect ruling pyr 1) to keep REQ-RUN-0365 within four
statements; the two `mcp_app` rules and their acceptance criterion moved
verbatim. The schema states these rules with the `if` and `then` keywords.
[REQ-RUN-0334](../../requirements.md) owns what `ui` and `mcp_app` do.

**MUST statements:**

- The schema MUST reject an answers object whose `mcp_app` is `true` and whose `mcp` is `false`.
- The schema MUST reject an answers object whose `mcp_app` is `true` and whose `ui` is `none`.

### Rationale

A conditional requirement held outside the schema would be a second
definition of the options that the wizard, the driver and sc-lint could
disagree on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` validates answers objects with `mcp_app` `true` against the schema: validation fails when `mcp` is `false` and when `ui` is `none`, and succeeds when `mcp` is `true` and `ui` is `web` or `web-desktop`. Amended 2026-12-19 (phase-j).

### Dependencies

**Related:**

- REQ-RUN-0365
- REQ-RUN-0401
- REQ-RUN-0366
