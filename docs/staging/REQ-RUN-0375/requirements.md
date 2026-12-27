# Requirement: Repository layout: root paths outside the workspace

**Status:** Active  
**Version:** 1.0.1  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

---

## REQ-RUN-0375: Repository layout: root paths outside the workspace

**Status:** Active  

### Requirement Statement

Root path table (none of these is a workspace member):

| Path | Contents |
|---|---|
| `template/` | the `cargo-generate` template root, including `template/cargo-generate.toml`, `template/AGENTS.md.j2` and `template/CLAUDE.md.j2` |
| `wizard/` | `wizard.json`, `answers.schema.json` (the options contract; its presence is required by [REQ-RUN-0401](../REQ-RUN-0401/requirements.md) statement 1, not by this record), `pages/` (wizard HTML pages), `fixtures/` (one answers JSON file per tested variant) |
| `scripts/` | `new_project.py` (the generation driver) and `run_wizard.py` |
| `tests/unit/` | contract tests for the generator: schema validity, key-set match, invalid fixtures failing closed |
| `examples/spike/` | the throwaway spike; present only until the `v0.1.0` tag ([REQ-RUN-0103](../../requirements.md)) |
| `docs/` | requirements and architecture files; the ADRs are sections of the architecture files |
| `boundaries/` | one directory per workspace member of the [REQ-RUN-0001](../REQ-RUN-0001/requirements.md) table, holding its `sc-lint-boundary` manifest; a crate that is not a workspace member has none (D34) ([REQ-RUN-0381](../REQ-RUN-0381/requirements.md)) |
| `Justfile` | the `just` recipes, including `just new <dest>` |
| `.github/workflows/` | crate CI and the template fixture-matrix CI |

**MUST statements:**

- The repository root MUST contain each path of the root path table.
- Each ADR MUST be a section of an architecture file.

**MUST NOT statements:**

- A file from `wizard/` or `scripts/` MUST NOT be placed inside `template/`.
- The repository MUST NOT contain a `docs/adr/` directory.

### Rationale

This record holds the root-path rules split out of [REQ-RUN-0001](../REQ-RUN-0001/requirements.md). Keeping wizard and driver files out of `template/` means no generated project ever contains a wizard or driver file; this record owns that rule, and records about the wizard or the driver refer to it. The sc-runtime design's `docs/adr/` directory is not used, so ADRs have one home. Decided in this document: ADRs live in the architecture files (`docs/architecture.md` and `docs/<crate>/architecture.md`). Amended 2026-12-27 (phase-m, decision D34): the `boundaries/` row covers workspace members of the REQ-RUN-0001 table only.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each path in the root path table exists at the repository root, with `examples/spike/` exempt at and after the `v0.1.0` tag.
- [ ] `find template -path '*wizard*' -o -name 'new_project.py' -o -name 'run_wizard.py'` prints nothing.
- [ ] `test -d docs/adr` fails, and `grep -c '^## ADR-' docs/architecture.md` prints a number greater than 0.

### Related Documents

- [REQ-RUN-0001](../REQ-RUN-0001/requirements.md) - the workspace and its members.

---
