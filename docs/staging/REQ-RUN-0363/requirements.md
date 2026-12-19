# Requirement: Options contract: the driver takes option names and defaults from the schema

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0363: Options contract: the driver takes option names and defaults from the schema

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0401 on 2026-12-19 (phase-j) by concern; REQ-RUN-0401 keeps the schema file itself.

The driver `scripts/new_project.py` validates an answers object against the
schema. Sprint `b-8` removes the v0.1 reserved-database driver check; the
driver holds no extra `db` rejection list. Amended 2026-10-25.

**MUST statements:**

- The driver MUST read the option names from the schema.
- The driver MUST read the option defaults from the schema.

**MUST NOT statements:**

- The driver MUST NOT hold a list of option names of its own.
- The driver MUST NOT hold a list of option defaults of its own.

### Rationale

The wizard, the driver, `template/cargo-generate.toml` and sc-lint all need
the option set. One definition is the only way they cannot disagree; a list
held by the driver could drift from the schema.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection: `scripts/new_project.py` contains no list of option names or option defaults of its own; it reads both from the schema.
- [ ] Inspection: `scripts/new_project.py` holds no `db` rejection list of its own; sprint `b-8` removes the v0.1 reserved-database check. Amended 2026-10-25.

### Dependencies

**Related:**

- REQ-RUN-0401
- REQ-RUN-0364
- REQ-RUN-0365
- REQ-RUN-0366
- REQ-RUN-0367

### Related Documents

None.
