# `sc-error` Requirements

**ID Range:** REQ-SER-0001 through REQ-SER-0003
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
| REQ-SER-0001 through REQ-SER-0003 | Requirements | - |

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

---

## REQ-SER-0002: `Error::is` and `Error::class_is` compare an error's code and class

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Source: architect decision D80 ([sc-runtime decisions](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)), from the atm-core review by fenix, requested by owner Rand. `sc_error::Error` gains two public methods: `pub fn is(&self, code: Code) -> bool` and `pub fn class_is(&self, class: Class) -> bool`, where `Code` and `Class` are `sc_error::Code` and `sc_error::Class` (the types of the constants `error_codes!` generates and of `Error::code()` and `Error::class()`).

**MUST statements:**

- `Error::is(code)` MUST return true exactly when `Error::code()` equals `code`.
- `Error::class_is(class)` MUST return true exactly when `Error::class()` equals `class`.

**MUST NOT statements:**

- `sc_error::Error` MUST NOT implement `PartialEq`.

### Rationale

Consumers such as atm-core branch on an error's code or class; a named test reads better than `error.code() == CODE` and keeps comparison on the code, not on the whole error. Two errors with the same code differ in message, fields and source, so whole-error equality stays undefined (D79 item 4).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test builds an error from a generated code `A` and asserts `is(A)` is true and `is(B)` is false for another generated code `B`.
- [ ] A test asserts `class_is` is true for the error's class and false for another class.
- [ ] A compile-fail test asserts `error_a == error_b` does not compile.

### Related Documents

**External References:**

- [D80](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)

---

## REQ-SER-0003: Optional `serde` feature: `Serialize for Error` writes the `to_json` document

**Status:** Active
**Version:** 1.3.1
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Source: architect decision D80 ([sc-runtime decisions](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)), from the atm-core review by fenix, requested by owner Rand. The `sc-error` crate has an optional cargo feature named `serde`, off by default. With the feature on, `sc_error::Error` implements `serde::Serialize`. Consumers that read sc-error/1 documents use `sc_error_http::ErrorDocument`. In `crates/sc-error/Cargo.toml`, `serde` is a dependency declared `optional = true`, and `serde_json` is a dev-dependency.

**MUST statements:**

- With the `serde` feature on, `serde_json::to_value(&error)` MUST equal the JSON value parsed from `Error::to_json()` of the same error.
- The `serde` feature of `crates/sc-error/Cargo.toml` MUST enable only the optional dependency `serde`.
- With the `serde` feature off, `cargo tree -p sc-error -e normal` MUST list neither the `serde` crate nor the `serde_json` crate.

**MUST NOT statements:**

- `sc_error::Error` MUST NOT implement `serde::Deserialize`.

### Rationale

Consumers that embed an error in a larger serde structure need `Serialize`. An `Error` holds static codes that cannot be rebuilt from text, so `Deserialize` is declined; `ErrorDocument` in sc-error-http is the read form. Keeping the feature optional leaves default builds free of serde and serde_json. `Serialize` writes a plain map whose keys, order and values are those of the sc-error/1 document, so an `Error` serializes correctly as a struct field, under `#[serde(flatten)]`, inside an internally tagged enum and in non-JSON formats such as TOML, with no private key. sc-error ADR-0001 section 1 keeps the default build dependent only on `sc-error-macros`, with sc-error writing its JSON itself, so byte equality across formatters is not required; value equality is the contract.

Amended 2026-12-27 (phase-m, ruling run-phase-m.67): the `serde` feature enables two optional dependencies, `serde` and `serde_json`, both activated only by that feature; with the feature off neither is a dependency.

Amended 2026-12-27 (decision D91): the first statement tightens from value equality to byte equality (per D81). `Serialize` writes a plain map whose keys, order and values are those of the sc-error/1 document, so an `Error` serializes correctly as a struct field, under `#[serde(flatten)]`, inside an internally tagged enum and in non-JSON formats such as TOML, with no private key.

Amended 2026-12-27 (decision D93): the first statement returns to value equality (withdrawing the D91 byte equality), and the manifest is stated as it is: the `serde` feature enables the optional `serde` dependency only; `serde_json` is a dev-dependency, not a normal one. The run-phase-m.67 amendment's two-optional-dependency wording is superseded.

Amended 2026-12-27 (decision D93, arch-comp recheck): the value-equality comparison parses `Error::to_json()` with `serde_json`'s `float_roundtrip` feature enabled, as sc-error's dev-dependency does, because without it some floats parse inexactly.

### Success Criteria

**Acceptance Criteria:**

- [ ] With `--features serde`, a test asserts `serde_json::to_value(&error)` equals `serde_json::from_str::<serde_json::Value>(&error.to_json())` for an error with fields (including a non-integer `f64` detail), hints and a cause, with `serde_json`'s `float_roundtrip` feature enabled for the parse, as sc-error's dev-dependency does.
- [ ] With `--features serde`, a test asserts the same value equality for an error whose details nest 130 levels deep.
- [ ] With `--features serde`, a test serializes an `Error` as a field of a `#[derive(Serialize)]` struct and asserts the field holds the sc-error/1 document.
- [ ] With `--features serde`, a test serializes an `Error` under `#[serde(flatten)]` and asserts the output holds the sc-error/1 document's keys and no other key from the error.
- [ ] With `--features serde`, a test serializes an `Error` inside an internally tagged enum (`#[serde(tag = "...")]`) and asserts serialization succeeds with the sc-error/1 document's keys.
- [ ] With `--features serde`, a test serializes an `Error` to TOML and asserts the output holds no key outside the sc-error/1 document's keys. An error with a null detail makes TOML serialization fail, because TOML has no null; the rustdoc names this.
- [ ] `crates/sc-error/Cargo.toml` declares `serde` with `optional = true` and `serde_json` under `[dev-dependencies]` only, and its `serde` feature lists only `dep:serde`.
- [ ] `cargo tree -p sc-error -e normal` without features lists neither `serde` nor `serde_json`.
- [ ] A compile-fail test asserts `serde_json::from_str::<sc_error::Error>` does not compile with `--features serde`.

### Related Documents

**External References:**

- [D80](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
- [D91](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
- [D93](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
