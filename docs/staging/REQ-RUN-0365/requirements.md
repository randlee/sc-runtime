# Requirement: Options contract: the schema states conditional requirements between options

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-23  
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
Amended 2026-12-23 (phase-l, architect ruling pyr 1): the two `mcp_app`
rules moved verbatim to [REQ-RUN-0391](../REQ-RUN-0391/requirements.md), and
the schema states the `python_wheel` rule of
[REQ-RUN-0386](../../requirements.md) with `if` and `then`.
The `port` conditional requirement (required unless `ui` is `none`) is
stated by [REQ-RUN-0380](../REQ-RUN-0380/requirements.md), which owns the `port` answer.

**MUST statements:**

- For every conditional requirement between options, the schema MUST state that requirement.
- The schema MUST reject an answers object whose `cron` is `true` and whose `db` is not `sqlite`, `sqlite-postgres` or `sqlite-mysql`.
- The schema MUST reject an answers object whose `python_wheel` is `true` and whose `script_endpoints` is `false`.

### Rationale

A conditional requirement held outside the schema would be a second
definition of the options that the wizard, the driver and sc-lint could
disagree on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` validates answers objects with `cron` `true` against the schema: validation fails when `db` is `none`, `postgres` or `mysql`, and succeeds when `db` is `sqlite`, `sqlite-postgres` or `sqlite-mysql`. Amended 2026-12-08.
- [ ] A unit test under `tests/unit/` validates answers objects with `python_wheel` `true` against the schema: validation fails when `script_endpoints` is `false`, and succeeds when `script_endpoints` is `true`. Added 2026-12-23 (phase-l).

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0363
- REQ-RUN-0364
- REQ-RUN-0366
- REQ-RUN-0367
- REQ-RUN-0380
- REQ-RUN-0386
- REQ-RUN-0391

### Related Documents

[REQ-RUN-0334](requirements.md) does not yet import.
