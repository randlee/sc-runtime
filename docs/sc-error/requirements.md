# `sc-error` Requirements

**ID Range:** REQ-SER-0001 through REQ-SER-0001
**Status:** Draft
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

---

Crate-level requirements for the `sc-error` core crate (`crates/sc-error` in
the randlee/sc-error repository). Extracted from architect ruling
run-phase-m.52 (hex-arch-1, 2026-12-27, under D76). Entries follow the shared
SC requirement template: each has the sections **Requirement Statement**,
**Rationale** and **Success Criteria**, in that order. Every id is binding and
is never reused.

## Purpose

`sc-error` is the core error crate: it defines `sc_error::Error` and the
canonical sc-error/1 JSON Schema (`schema/error-1.json`), which it is the one
source of for every consuming crate.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-SER-0001 through REQ-SER-0001 | Requirements | - |

---

## REQ-SER-0001: Public `ERROR_SCHEMA` constant holds the packaged sc-error/1 schema

**Status:** Active
**Version:** 1.1.0

### Requirement Statement

The `sc-error` crate (`crates/sc-error` in the randlee/sc-error repository) exposes the canonical sc-error/1 JSON Schema as a public string constant.

**MUST statements:**

- The `sc-error` crate MUST export `pub const ERROR_SCHEMA: &str` defined as `include_str!("../schema/error-1.json")`.
- The published `sc-error` crate package MUST include the file `schema/error-1.json`, so that `cargo package --list -p sc-error` lists it.
- The text of `ERROR_SCHEMA` MUST equal the bytes of the packaged file `schema/error-1.json`.

**MUST NOT statements:**

- A crate other than `sc-error`, including `sc-error-http`, MUST NOT re-export `ERROR_SCHEMA`.

### Rationale

Architect ruling run-phase-m.52 (hex-arch-1, 2026-12-27, under D76): sc-command needs the canonical error-1.json at compile time to remove its hand-written schema copy. The schema file belongs to sc-error core, so core is its one source; sc-command already depends on sc-error directly, so `sc-error-http` needs no re-export.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2: `ERROR_SCHEMA` first ships in sc-error 0.2.2; published 0.2.1 lacks it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test in the randlee/sc-error repository parses `ERROR_SCHEMA` as JSON and asserts that its `properties.schema.const` value is `sc-error/1`.
- [ ] A test in the randlee/sc-error repository asserts that `ERROR_SCHEMA` equals the bytes of `crates/sc-error/schema/error-1.json`.
- [ ] `cargo package --list -p sc-error` output includes `schema/error-1.json`.
- [ ] A search of the published crates other than `sc-error` finds no `pub use` of `ERROR_SCHEMA`.