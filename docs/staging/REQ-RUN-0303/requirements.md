# Requirement: Template options in v0.1: project name and `db`

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0303: Template options in v0.1: project name and `db`

**Status:** Active  

### Requirement Statement

"v0.1" is the first release of the template. The generation options are defined in `wizard/answers.schema.json` and mirrored as placeholders in `template/cargo-generate.toml`.

The list of options (project name, a string; `db`, a string enum of `none`, `sqlite`, `postgres`, `mysql`, `sqlite-postgres`, and `sqlite-mysql`; `mcp`, a boolean; the licence, a string whose default is `MIT`), their types and the rule that the list is closed are owned by REQ-RUN-0401. `both` is not a value. Amended 2026-10-25. This record owns what the project name and `db` do to the rendered project. What `mcp` does is owned by REQ-RUN-0359, what the licence does by REQ-RUN-0360, and what `ui` and `mcp_app` add by REQ-RUN-0361 (split from this record 2026-12-19, phase-j). An option includes or excludes whole files through a conditional `ignore` list in `template/cargo-generate.toml` (with `mcp` equal to `false`, `crates/daemon/src/mcp.rs` is ignored), and differences inside a file stay within fewer than ten conditional lines across all template `.rs` files: both obligations are owned by REQ-RUN-0304 (items 3 and 1). The `ignore` mechanism and its syntax are recorded in ADR-RUN-0402, which sprint a-1 made Active.

REQ-RUN-0326 owns the database layouts. v0.1 shipped the SQLite store only. Sprint `b-8` accepts the six `db` values above. A value outside that enum, including `both`, fails schema validation in `scripts/new_project.py` before `cargo generate` runs; that the driver then fails closed (exits non-zero, does not run `cargo generate`, creates no destination directory) is owned by REQ-RUN-0403. REQ-RUN-0329 names each generated package with the project name. REQ-RUN-0330 puts row structs in `<project>-schema`. Amended 2026-10-25.

That the schema's keys and the placeholders of `template/cargo-generate.toml` always match, so a new option is added to both together, is owned by REQ-RUN-0402 (the key-set test).

Open (not decided): the key name of the project-name option, and whether it is a template placeholder or only `cargo generate`'s `--name` argument, are not decided (REQ-RUN-0402 owns the question).

Open (not decided): the defaults of `db` and `mcp` are not decided.

`both` is outside the enum and fails schema validation (REQ-RUN-0403). The v0.1 reserved-database check is removed by sprint `b-8`. Amended 2026-10-25.

Open (not decided): the file names of the `mcp`-off fixture and of the invalid `db = postgres` answers file are not decided; only `wizard/fixtures/sqlite-mcp.json` is named.

**MUST statements:**

- The generated project MUST carry the project name of the answers object as its name.
- The generated project MUST contain the database layout that its `db` value names.

### Rationale

Phase b generates every layout in REQ-RUN-0326, including MySQL, in one phase with the pairing and the adaptor. v0.1 shipped SQLite only. The answers schema is a published contract that the sc-lint project also reads, so its shape should not change when Postgres arrives; reserving the enum values now keeps it stable. Varying whole files, not lines within files, keeps every template source file readable and compilable as Rust.

### Success Criteria

**Acceptance Criteria:**

- [ ] `template/cargo-generate.toml` defines a placeholder named `db`, a placeholder named `mcp` and a placeholder for the licence (its name follows the licence OPEN of REQ-RUN-0401). Once the project-name question above is decided: it defines, or does not define, a project-name placeholder as decided. (The schema side is checked by REQ-RUN-0401.)
- [ ] A unit test runs the driver with an answers file whose `db` is `both`. The run exits non-zero, does not invoke `cargo generate`, and creates no destination directory. `both` fails schema validation. Amended 2026-10-25.

### Dependencies

**Related:**

- REQ-RUN-0359
- REQ-RUN-0360
- REQ-RUN-0361
- REQ-RUN-0401

### Related Documents

Records in `docs/requirements.md` and `docs/architecture.md` that this record refers to: REQ-RUN-0304, REQ-RUN-0326, REQ-RUN-0329, REQ-RUN-0330, REQ-RUN-0402, REQ-RUN-0403, ADR-RUN-0402.