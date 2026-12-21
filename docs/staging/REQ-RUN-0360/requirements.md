# Requirement: Template licence option sets the licence of every generated crate

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0360: Template licence option sets the licence of every generated crate

**Status:** Active  

### Requirement Statement

Split from REQ-RUN-0303 item 1 (2026-12-19, phase-j). REQ-RUN-0401 owns the licence option, its type and its default `MIT`.

Open (not decided): whether the template also renders a licence file into the generated project, and for which licence values, is not decided. The licence text of a project that is not MIT licensed is not something this template can supply.

**MUST statements:**

- Every crate's `Cargo.toml` in the generated project MUST state the licence of the answers object.
- When the answers object supplies no licence, every crate's `Cargo.toml` in the generated project MUST state `MIT`.

**MUST NOT statements:**

- When the answers object supplies a licence other than `MIT`, any `Cargo.toml` of the generated project MUST NOT contain `MIT`.

### Rationale

The generator is used for projects that are not MIT licensed and not open source, so `MIT` is only the default and never leaks into a project that chose another licence.

### Success Criteria

**Acceptance Criteria:**

- [ ] Generating from the fixture whose licence is not `MIT` (REQ-RUN-0403) yields a project in which every crate's `Cargo.toml` states that licence, and `grep -rn 'MIT' --include=Cargo.toml .` in the project prints nothing.
- [ ] Generating with plain `cargo generate` and accepting the licence placeholder's default yields a project in which every crate's `Cargo.toml` states `MIT`.

### Dependencies

**Related:**

- REQ-RUN-0303
- REQ-RUN-0401

### Related Documents

Records in `docs/requirements.md` and `docs/architecture.md` that this record refers to: REQ-RUN-0403.