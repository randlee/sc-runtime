# Requirement: Options contract: what the schema states for each option

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0364: Options contract: what the schema states for each option

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0401 on 2026-12-19 (phase-j) by concern; REQ-RUN-0401 keeps the schema file itself.

The consumers of the schema are: the wizard (emits an object of this shape),
the driver `scripts/new_project.py` (validates against it), the placeholders
in `template/cargo-generate.toml` (use the same key names), and sc-lint.

Placeholders in `template/cargo-generate.toml` are `[placeholders.<name>]`
tables whose `type` is `string`, `bool`, or `array`. Values reach them from
a `[values]` file passed with `--template-values-file`. That syntax is
recorded in Active [ADR-RUN-0402](architecture.md). Sprint a-1 proved it
(rows V3a and V4a of [REQ-RUN-0102](requirements.md)).

OPEN: the property key for the project-name option is not decided.
That key is exempt from the placeholders of `template/cargo-generate.toml` by one named constant, because `cargo generate` takes the project name through `--name` ([ADR-RUN-0401](architecture.md) point 2; [REQ-RUN-0402](requirements.md) holds the key-set test).  
OPEN: the defaults of `db` and `mcp` are not decided.

**MUST statements:**

- For every option, the schema MUST state the option's name as a property key.
- For every option, the schema MUST state the option's JSON type.
- For every option that has a default, the schema MUST state that default.
- For every option whose values are an enum, the schema MUST list its allowed values.

### Rationale

Every consumer reads the option's key, type, default and allowed values from
the schema, so the schema must state each of them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` asserts that `db` is a string property whose `enum` is exactly `none`, `sqlite`, `postgres`, `mysql`, `sqlite-postgres`, `sqlite-mysql`, that `mcp` is a boolean property, that a string property for the project name exists, and that a string property for the licence exists whose default is `MIT` (its key name follows the licence OPEN of REQ-RUN-0367). Amended 2026-10-25.

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0363
- REQ-RUN-0365
- REQ-RUN-0366
- REQ-RUN-0367

### Related Documents

[ADR-RUN-0402](architecture.md), [REQ-RUN-0102](requirements.md) and
[REQ-RUN-0402](requirements.md) do not yet import.
