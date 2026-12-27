# Requirement: Options contract `wizard/answers.schema.json`

**Status:** Active  
**Version:** 0.4.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0401: Options contract `wizard/answers.schema.json`

**Status:** Active  

### Requirement Statement

An answers object is the JSON file that drives project generation; it is
written by hand, by an agent, or by the Wyvern wizard under `wizard/`. The
schema is the file `wizard/answers.schema.json`.

The schema is a published contract: the sc-lint project reads the same
answers object and the same schema to install lint and `just` infrastructure
into a generated project. Amended 2026-12-19 (phase-j): the schema version is 3.

The obligations on the options the schema defines are split by concern:
REQ-RUN-0363 (the driver reads the schema), REQ-RUN-0364 (what the schema
states for each option), REQ-RUN-0365 (conditional requirements), REQ-RUN-0366
(the v0.1 option set) and REQ-RUN-0367 (the licence option).

The schema version is `x-schema-version`, an integer at the root of the schema, bumped when a breaking option change ships ([ADR-RUN-0401](architecture.md)).  
OPEN: the JSON Schema draft (the `$schema` value) is not decided.  
OPEN: the language and test runner of `tests/unit/` are not decided (the
driver is Python).

**MUST statements:**

- The repository MUST contain the file `wizard/answers.schema.json`.
- The schema MUST be a valid JSON Schema document.
- The top level of the schema MUST describe one answers object.
- The schema MUST carry a schema version.

### Rationale

The answers object and this schema are the entire interface between this
project and sc-lint, so the schema is versioned like any other published
contract. A schema that is not valid JSON Schema cannot be used by any
consumer to validate an answers object.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` loads `wizard/answers.schema.json` and asserts that it is a valid schema under the meta-schema named by its own `$schema` value.
- [ ] The same test asserts that the top-level `type` is `object`.
- [ ] The same test asserts that the schema version is present and non-empty.

### Dependencies

**Related:**

- REQ-RUN-0363
- REQ-RUN-0364
- REQ-RUN-0365
- REQ-RUN-0366
- REQ-RUN-0367

### Related Documents

Placeholders and the rendered-project behaviour are owned by records that do
not yet import: [REQ-RUN-0303](requirements.md) and
[REQ-RUN-0334](requirements.md).
