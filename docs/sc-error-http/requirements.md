# `sc-error-http` Requirements

**ID Range:** REQ-SEH-0001 through REQ-SEH-0007
**Status:** Draft
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

---

Crate-level requirements for `sc-error-http`. Extracted from the phase-m
anchors ANC-009 and ANC-011 (`docs/plans/phase-m/anchors.json`, locked by
Rand 2026-12-27). Entries follow the shared SC requirement template: each has
the sections **Requirement Statement**, **Rationale** and **Success
Criteria**, in that order. Every id is binding and is never reused.

## Purpose

`sc-error-http` is the HTTP extension for `sc-error`: it turns an
`sc_error::Error` into an HTTP response (status and sc-error/1 body). It
lives in `crates/sc-error-http` as a self-contained folder with no path into
sc-runtime, so its ownership can move to the sc-error repository later.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-SEH-0001 through REQ-SEH-0007 | Requirements | - |

---

## REQ-SEH-0001: Self-contained crate published as `sc-error-http` 0.2.4

**Status:** Active
**Version:** 1.3.0

### Requirement Statement

The crate lives in `crates/sc-error-http` of the randlee/sc-error repository. It depends on `sc-error` and on
nothing in sc-runtime.

**MUST statements:**

- The `crates/sc-error-http/Cargo.toml` manifest MUST declare its `sc-error` dependency as `sc-error.workspace = true`, the randlee/sc-error workspace dependency at version `0.2.4`.
- The crate MUST be published to crates.io under the name `sc-error-http` at version `0.2.4`.

**MUST NOT statements:**

- The `crates/sc-error-http/Cargo.toml` manifest MUST NOT declare a dependency on any sc-runtime crate.

### Rationale

Owner words, ANC-009: "We should also build http extensions that can be
added to sc-error." Owner words, ANC-011: "Yes.  Use same version as
sc-error 0.2.0". A crate with no path into sc-runtime can move to the
sc-error repository without change. The requirement has no upper bound so
later sc-error releases stay usable.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-http`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.2.0, decisions D64 and D65): the crate is a member of the randlee/sc-error Cargo workspace and declares `sc-error` through that workspace's `[workspace.dependencies]` entry, `{ path = "crates/sc-error", version = "0.2.1" }`, in lockstep with the workspace; this replaces the `>=0.2.0` requirement for this crate. sc-runtime crates keep their `>=0.2.0` floor on sc-error.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata` for `crates/sc-error-http` lists `sc-error` with requirement `=0.2.4`, resolved to the `crates/sc-error` path of the workspace.
- [ ] `cargo metadata` for `crates/sc-error-http` lists no dependency whose package is a member of the sc-runtime workspace.
- [ ] `cargo package -p sc-error-http` produces `sc-error-http-0.2.4.crate`.

### Related Documents

**External References:**

- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEH-0002: HTTP status from a caller-supplied class-to-status table

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

The crate maps an `sc_error::Error` to an HTTP status by the error's class.
The table is data the caller supplies. The crate's default table is:

| Class | HTTP status |
|---|---|
| `ARGUMENT` | 400 |
| `USAGE` | 400 |
| `IO` | 500 |
| `INTERNAL` | 500 |

**MUST statements:**

- The HTTP status for an `sc_error::Error` MUST be the status that the class-to-status table gives for the error's class.
- The default class-to-status table MUST contain exactly the four entries of the table above.
- The HTTP status for an `sc_error::Error` whose class has no entry in the class-to-status table MUST be 500.

### Rationale

Owner words, ANC-009: "We should also build http extensions that can be
added to sc-error." A table supplied as data lets each service map its own
classes without code in this crate.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test supplies a table mapping a test class to 404 and asserts an error of that class maps to 404.
- [ ] A test asserts the default table maps `ARGUMENT` and `USAGE` to 400 and `IO` and `INTERNAL` to 500, and has no other entries.
- [ ] A test asserts an error whose class is absent from the table maps to 500.

### Related Documents

**External References:**

- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEH-0003: Response body is the sc-error/1 document

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- The HTTP response body for an `sc_error::Error` MUST be byte-equal to the string `Error::to_json` returns for that error.
- The HTTP response for an `sc_error::Error` MUST carry the `Content-Type` header value `application/json`.

### Rationale

Owner words, ANC-009: "We should also build http extensions that can be
added to sc-error." The anchor names the body as the sc-error/1 document;
reusing `Error::to_json` keeps one serialisation.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test builds the response for an error and asserts its body bytes equal `Error::to_json` of that error.
- [ ] A test asserts the response's `Content-Type` header is `application/json`.

### Related Documents

**External References:**

- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEH-0004: axum `IntoResponse` adapter behind the optional `axum` feature

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- With the cargo feature `axum` enabled, the crate MUST provide an implementation of `axum::response::IntoResponse` that produces the HTTP response for an `sc_error::Error`.

**MUST NOT statements:**

- The `default` feature list of `crates/sc-error-http/Cargo.toml` MUST NOT include the `axum` feature.

### Rationale

Owner words, ANC-009: "We should also build http extensions that can be
added to sc-error." sc-runtime's HTTP transport uses axum; keeping the
adapter optional leaves the crate free of axum for other users.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo test -p sc-error-http --features axum` runs a test that converts an error with `into_response()` and checks status and body.
- [ ] `cargo tree -p sc-error-http -e normal` with default features lists no `axum` package.

### Related Documents

**External References:**

- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEH-0005: `ErrorDocument`, the serde form of the sc-error/1 document

Added 2026-12-27 (architect answers pyr, phase-m planning, under ANC-003 and ANC-009; reversible, reported to Rand): `sc_error::Error` has no `Deserialize` in sc-error 0.2.0, so a client parses the sc-error/1 document into this crate's `ErrorDocument`.

**Status:** Active
**Version:** 1.1.1
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- The crate MUST export a public type `ErrorDocument` whose serialised JSON object has exactly the keys of the sc-error/1 document.
- `ErrorDocument` MUST implement the `ErrorDocument` trait set.
- For every `sc_error::Error`, `ErrorDocument::to_json` of the `ErrorDocument` built from it with `From<&sc_error::Error>` MUST return a JSON string byte-equal to `Error::to_json` of that error.
- For an sc-error/1 document that `Error::to_json` wrote and whose `details` and `cause` nest at most 128 levels, deserialising an `ErrorDocument` from it and serialising it again MUST yield a JSON value equal to the input.

### Rationale

sc-error 0.2.0 has no third-party dependencies and so no `Deserialize`; a client that receives the sc-error/1 document still needs a typed value it can compare and clone. One serde type next to the HTTP mapping keeps the server's document and the client's parsed value identical, and a lossless round trip lets a CLI reprint a daemon's error unchanged (REQ-CMD-0006).

Amended 2026-12-27 (decision D92): serialisation uses serde_json's spelling, so it is byte-equal to `Error::to_json`; the round trip covers documents sc-error writes within the nesting-depth limit of 128 (serde_json's default); numbers beyond f64 precision and unknown top-level keys are outside it. `validate_document` and the `ErrorDocument` parse both reject a document nested deeper than 128 levels with the same error; the acceptance criteria test that rejection.

Amended 2026-12-27 (decision D93): the D92 note's first clause is withdrawn. Only `ErrorDocument::to_json`, which uses the same private formatter as `Error::to_json` (decision D49), is byte-equal to `Error::to_json`; `serde_json::to_string` of an `ErrorDocument` is equal in value only, since serde_json spells some numbers and escapes (for example `1e21`, `\b` and `\f`) differently. The depth-128 limit and its rejection stand.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test serialises an `ErrorDocument` with `serde_json::to_value` and asserts its keys are exactly `schema`, `code`, `class`, `severity`, `message`, `details`, `hints` and `cause`.
- [ ] A compile-time check requires `ErrorDocument: serde::Serialize + serde::de::DeserializeOwned + Clone + PartialEq + Debug`.
- [ ] A unit test builds an `sc_error::Error` with a hint and a field, converts it with `ErrorDocument::from(&error)`, and asserts the string `ErrorDocument::to_json` returns is byte-equal to `error.to_json()`.
- [ ] A unit test deserialises a document whose `details` is a nested object holding an array, a number, a string, a boolean and `null`, serialises it again, and asserts equality with the input.
- [ ] A unit test round-trips a document whose `details` nest exactly 128 levels and asserts equality with the input.
- [ ] A unit test asserts that a document nested 129 levels is rejected by `validate_document` and by `ErrorDocument` deserialisation, with the same error.

### Implementation Notes

`details` is held as an ordered `sc_error::Field` object (decision D95), so key order and values survive unchanged; the spelling of numbers is not kept.

### Related Documents

**Requirements:**

- REQ-SEH-0003
- REQ-CMD-0001
- REQ-CMD-0002
- REQ-CMD-0006

**External References:**

- [ANC-003](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

## REQ-SEH-0006: `sc-error-http` is a self-contained module outside the sc-runtime workspace

**Status:** Active
**Version:** 1.4.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Added 2026-12-27 (phase-m, architect decision D7; the module record [REQ-SEH-0001](requirements.md) states the crate name, version and dependencies). The sc-runtime workspace is the Cargo workspace that the repository root `Cargo.toml` declares. An sc-runtime crate is a member of that workspace.

**MUST statements:**

- The `crates/sc-error-http` folder of the randlee/sc-error repository MUST hold the requirement records of `sc-error-http` in its own `crates/sc-error-http/docs/` folder.
- `sc-error-http` 0.2.4 MUST be published to crates.io before every sc-runtime crate that depends on it is published.
- The pull-request CI of the randlee/sc-error repository MUST run the tests of `sc-error-http` with `crates/sc-error-http` as the working directory.
- The `crates/sc-error-http/Cargo.toml` manifest MUST declare `version.workspace = true`, as a member of the randlee/sc-error repository's Cargo workspace.


### Rationale

Owner words, ANC-011: "Yes.  Use same version as sc-error 0.2.0". Architect decision D7: the extension modules are outside the sc-runtime workspace, so they are not in its shared-version release and can move to the sc-error repository with their records. crates.io rejects a crate whose dependency is not yet published, so this crate goes first. Amended 2026-12-27 (version 1.1.0, architect decision D33): the module is outside the sc-runtime workspace, so the workspace test run does not reach it; one pull-request workflow, `.github/workflows/sc-error-ext.yml`, runs each extension module's tests from its own folder, and this module's track owns its job in it.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-http`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.3.0, decision D64): `sc-error-http` is a member of the randlee/sc-error repository's Cargo workspace and takes the workspace version, the sc-error version; it declares `sc-error` through the randlee/sc-error workspace dependency, version 0.2.1, in lockstep with the workspace (decision D65). This supersedes the earlier rule that the module is not a member of a repository-root workspace.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata --no-deps` at the randlee/sc-error repository root lists `sc-error-http` among `workspace_members`, with the same version as `sc-error`.
- [ ] `crates/sc-error-http/docs/requirements.md` exists and holds every `REQ-SEH` record.
- [ ] The crates.io publish time of `sc-error-http` 0.2.4 is earlier than that of every sc-runtime crate whose manifest depends on `sc-error-http`.
- [ ] A randlee/sc-error workflow that runs on `pull_request` has a job step that runs `cargo test` with `working-directory: crates/sc-error-http`, and that job passes on the pull request that adds it.

### Related Documents

**Requirements:**

- REQ-SEH-0001

**External References:**

- [ANC-009](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEH-0007: Caller-supplied default status for unmapped classes

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Source: architect decision D80 ([sc-runtime decisions](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)), from the atm-core review by fenix, requested by owner Rand. It reverses D79 item 2. The crate adds `pub fn status_or(error: &Error, table: &StatusTable, default: u16) -> u16` and `pub fn status_for_class_or(class: &str, table: &StatusTable, default: u16) -> u16`. A class that has an entry in the class-to-status table keeps that entry's status. `status` and `status_for_class` keep 500 for an unmapped class (REQ-SEH-0002).

**MUST statements:**

- `status_or` and `status_for_class_or` MUST return `default` for a class that has no entry in the class-to-status table.

### Rationale

A service whose unmapped classes should not be 500 (atm-core asked for this) can state its fallback without listing every class. The functions without a default stay as they are, so existing callers see no change.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test asserts `status_or` with default 503 returns 503 for an error whose class is absent from the table, and the table's status for a mapped class.
- [ ] A test asserts `status_for_class_or` with default 503 returns 503 for an absent class name.
- [ ] A test asserts `status` still returns 500 for an absent class.

### Related Documents

**External References:**

- [D80](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
