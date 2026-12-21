# Requirement: Options contract: the schema states conditional requirements between options

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0365: Options contract: the schema states conditional requirements between options

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0401 on 2026-12-19 (phase-j) by concern; REQ-RUN-0401 keeps the schema file itself.

The schema states the `cron` conditional requirement with the `if` and
`then` keywords. Amended 2026-12-08 (issue #364). Amended 2026-12-19
(phase-j): the schema states the `mcp_app` rule with `if` and `then`;
[REQ-RUN-0334](requirements.md) owns what `ui` and `mcp_app` do.
The `port` conditional requirement (required unless `ui` is `none`) is
stated by [REQ-RUN-0380](../REQ-RUN-0380/requirements.md), which owns the `port` answer.

**MUST statements:**

- For every conditional requirement between options, the schema MUST state that requirement.
- The schema MUST reject an answers object whose `cron` is `true` and whose `db` is not `sqlite`, `sqlite-postgres` or `sqlite-mysql`.
- The schema MUST reject an answers object whose `mcp_app` is `true` and whose `mcp` is `false`.
- The schema MUST reject an answers object whose `mcp_app` is `true` and whose `ui` is `none`.

### Rationale

A conditional requirement held outside the schema would be a second
definition of the options that the wizard, the driver and sc-lint could
disagree on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` validates answers objects with `cron` `true` against the schema: validation fails when `db` is `none`, `postgres` or `mysql`, and succeeds when `db` is `sqlite`, `sqlite-postgres` or `sqlite-mysql`. Amended 2026-12-08.
- [ ] A unit test under `tests/unit/` validates answers objects with `mcp_app` `true` against the schema: validation fails when `mcp` is `false` and when `ui` is `none`, and succeeds when `mcp` is `true` and `ui` is `web` or `web-desktop`. Amended 2026-12-19 (phase-j).

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0363
- REQ-RUN-0364
- REQ-RUN-0366
- REQ-RUN-0367
- REQ-RUN-0380

### Related Documents

[REQ-RUN-0334](requirements.md) does not yet import.
