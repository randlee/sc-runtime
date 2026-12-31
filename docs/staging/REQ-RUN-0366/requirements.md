# Requirement: Options contract: the schema defines exactly the v0.1 options

**Status:** Active  
**Version:** 1.4.0
**Created:** 2026-12-19  
**Last Updated:** 2026-12-31
**Owner:** Rand Lee  

---

## REQ-RUN-0366: Options contract: the schema defines exactly the v0.1 options

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0401 on 2026-12-19 (phase-j) by concern; REQ-RUN-0401 keeps the schema file itself.

No other file in the repository may introduce an option that is absent from
the schema. This item owns the list of v0.1 options. That the v0.1 list is
closed is decided in this document. Amended 2026-12-08 (issue #364): `cron`
is the fifth option. Amended 2026-12-19 (phase-j): `ui` and `mcp_app` are the
sixth and seventh options; [REQ-RUN-0334](requirements.md) owns what they do.
Amended 2026-12-19 (phase-j, owner ruling run-phase-j.3): `port` is the eighth
option; [REQ-RUN-0380](../REQ-RUN-0380/requirements.md) owns when it is required and the port map.
Amended 2026-12-23 (phase-l, architect ruling, ANC-016, ANC-010): `script_endpoints`
and `python_wheel` are the ninth and tenth options; REQ-RUN-0385 and
REQ-RUN-0386 own what they do. Amended 2026-12-24 (phase-l, architect ruling pyr, plan gate run-phase-l.32): `python_wheel` is deferred with REQ-RUN-0386 and sprint wh, so the v0.1 options are nine. Amended 2026-12-31 (phase-n D14, ANC-001): `ai` is the tenth option; REQ-RUN-0716 through REQ-RUN-0719 own what it does.

| Option | JSON type | Values the schema lists |
|---|---|---|
| project name | string | any non-empty string |
| `db` | string | `none`, `sqlite`, `postgres`, `mysql`, `sqlite-postgres`, `sqlite-mysql` |
| `mcp` | boolean | `true`, `false` |
| `cron` | boolean | `true`, `false` |
| `ui` | string | `none` (default), `web`, `web-desktop` |
| `mcp_app` | boolean | `true`, `false` (default); `true` requires `mcp` true and `ui` other than `none` |
| `port` | string | the TCP port of the generated daemon's endpoint; required unless `ui` is `none`; no default; a port listed in `docs/port-map.md` is refused ([REQ-RUN-0380](../REQ-RUN-0380/requirements.md)) |
| `script_endpoints` | boolean | `true` (default), `false` |
| `ai` | boolean | `true`, `false`; `true` requires `db` other than `none` ([REQ-RUN-0718](../../sc-runtime/staging/REQ-RUN-0718/requirements.md)) |
| licence | string | the licence of the generated project's crates; default `MIT` when the answers object does not supply it |

What each option does to the rendered project is owned by
[REQ-RUN-0303](requirements.md). Sprint `b-8` accepts the six `db` values.
`both` is not in the enum. A `db` value outside the six strings, including
`both`, fails schema validation. Amended 2026-10-25.

**MUST statements:**

- The schema MUST be the only definition of the generation options.
- In v0.1, the schema MUST define each of the v0.1 options.

**MUST NOT statements:**

- In v0.1, the schema MUST NOT define an option other than the v0.1 options.

### Rationale

The wizard, the driver, `template/cargo-generate.toml` and sc-lint all need
the option set. One definition is the only way they cannot disagree. A closed
list keeps the v0.1 interface with sc-lint fixed.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` asserts that the top-level `properties` object has exactly ten keys: `db`, `mcp`, `cron`, `ui`, `mcp_app`, `port`, `script_endpoints`, `ai`, the project-name key and the licence key (amended 2026-12-19, phase-j; amended 2026-12-23 and 2026-12-24, phase-l; amended 2026-12-31, phase-n D14). The schema version is the root keyword `x-schema-version` ([ADR-RUN-0401](architecture.md)), not a property, so the test also asserts that `x-schema-version` is an integer at the root of the schema and is not a key of `properties`. Amended 2026-12-08; amended 2026-12-19.

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0363
- REQ-RUN-0364
- REQ-RUN-0365
- REQ-RUN-0367
- REQ-RUN-0380

### Related Documents

[REQ-RUN-0303](requirements.md) and [REQ-RUN-0334](requirements.md) do not yet import.
