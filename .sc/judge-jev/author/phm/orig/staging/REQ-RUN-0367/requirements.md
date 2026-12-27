# Requirement: Options contract: the licence of a generated project is a generation input

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0367: Options contract: the licence of a generated project is a generation input

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0401 on 2026-12-19 (phase-j) by concern; REQ-RUN-0401 keeps the schema file itself.

The licence option is decided by the owner on 2026-09-20. The generator is
used for projects that are not MIT licensed and not open source. `MIT` is
only the default.

OPEN: the property key of the licence option, the form of its value (an
SPDX licence expression as Cargo's `license` field takes, or something else),
and how a project that is not open source states its licence (Cargo offers a
`license-file` field for non-SPDX licences) are not decided.

**MUST statements:**

- The licence of a generated project MUST be an input of generation.

**MUST NOT statements:**

- The template MUST NOT fix the licence of a generated project.

### Rationale

The generator is used for projects that are not MIT licensed and not open
source, so a licence fixed by the template would be wrong for them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test under `tests/unit/` asserts that a string property for the licence exists in the schema whose default is `MIT`.

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0363
- REQ-RUN-0364
- REQ-RUN-0365
- REQ-RUN-0366

### Related Documents

None.
