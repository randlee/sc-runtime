# `sc-error-py` Requirements

**ID Range:** REQ-SEP-0001 through REQ-SEP-0006
**Status:** Draft
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

---

Crate-level requirements for `sc-error-py`. Extracted from the phase-m
anchors ANC-008 and ANC-011 (`docs/plans/phase-m/anchors.json`, locked by
Rand 2026-12-27) and the Python guidance of sc-error 0.2.0 (strategies
document, section 8). Entries follow the shared SC requirement template: each
has the sections **Requirement Statement**, **Rationale** and **Success
Criteria**, in that order. Every id is binding and is never reused.

## Purpose

`sc-error-py` is the Python support for `sc-error`: it gives Python callers an
`sc_error::Error` as a Python value. It lives in `crates/sc-error-py` as a
self-contained folder with no path into sc-runtime, so its ownership can move
to the sc-error repository later.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-SEP-0001 through REQ-SEP-0006 | Requirements | - |

---

## REQ-SEP-0001: Self-contained crate published as `sc-error-py` 0.2.4

**Status:** Active
**Version:** 1.6.0

### Requirement Statement

Amended 2026-12-27 (phase-m, architect decision D47): the crate also depends on `serde_json` for `from_json`, because `sc-error` has no JSON parser.

The crate lives in `crates/sc-error-py` of the randlee/sc-error repository. It depends on `sc-error`, `sc-error-http`,
`serde_json` and `pyo3` and on nothing in sc-runtime.

Amended 2026-12-27 (phase-m, architect decision D76): the crate also depends on `sc-error-http`, to reuse its single sc-error/1 validator.

**MUST statements:**

- The `crates/sc-error-py/Cargo.toml` manifest MUST declare its `sc-error` dependency as `sc-error.workspace = true`, the randlee/sc-error workspace dependency at version `0.2.4`.
- The `crates/sc-error-py/Cargo.toml` manifest MUST declare its `sc-error-http` dependency as `sc-error-http.workspace = true`, the randlee/sc-error workspace dependency at version `0.2.4`.
- The `crates/sc-error-py/Cargo.toml` manifest MUST declare a dependency on `pyo3`.
- The `crates/sc-error-py/Cargo.toml` manifest MUST declare a dependency on `serde_json` with the caret version requirement `1`.
- The crate MUST be published to crates.io under the name `sc-error-py` at version `0.2.4`.

**MUST NOT statements:**

- The `crates/sc-error-py/Cargo.toml` manifest MUST NOT declare a dependency on any sc-runtime crate.

### Rationale

Owner words, ANC-008: "We can build Python and typescripts on the new repo, I
would recommend prototyping these as separate modules/tools as part of your
plan and we will move to sc-error repo." Owner words, ANC-011: "Yes.  Use
same version as sc-error 0.2.0". A crate with no path into sc-runtime can
move to the sc-error repository without change. The requirement has no upper
bound so later sc-error releases stay usable.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-py`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.3.0, decisions D64 and D65): the crate is a member of the randlee/sc-error Cargo workspace and declares `sc-error` through that workspace's `[workspace.dependencies]` entry, `{ path = "crates/sc-error", version = "0.2.1" }`, in lockstep with the workspace; this replaces the `>=0.2.0` requirement for this crate. sc-runtime crates keep their `>=0.2.0` floor on sc-error.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

Amended 2026-12-27 (decision D82): the `serde_json` requirement is the caret requirement `1` (`^1`), replacing `>=1`, so an untested serde_json 2 is not admitted.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata` for `crates/sc-error-py` lists `sc-error` with requirement `=0.2.4`, resolved to the `crates/sc-error` path of the workspace, and lists `pyo3`.
- [ ] `cargo metadata` for `crates/sc-error-py` lists `sc-error-http` with requirement `=0.2.4`, resolved to the randlee/sc-error workspace.
- [ ] `cargo metadata` for `crates/sc-error-py` lists `serde_json` with requirement `^1`.
- [ ] `cargo metadata` for `crates/sc-error-py` lists no dependency whose package is a member of the sc-runtime workspace.
- [ ] `cargo package -p sc-error-py` produces `sc-error-py-0.2.4.crate`.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [D47](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)
- [D76](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/decisions.md)

---

## REQ-SEP-0002: Frozen Python value class `ScError`

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

The crate provides a Python class `ScError` built from an `sc_error::Error`.

**MUST statements:**

- Assigning to any attribute of an `ScError` instance MUST raise a Python `AttributeError`.
- An `ScError` built from an `sc_error::Error` MUST expose the attributes `code`, `class_`, `severity`, `message`, `details` and `hints`, each equal to its document field in that error's sc-error/1 document.
- The `code` attribute of an `ScError` MUST be a Python `str`.
- The `to_json()` method of an `ScError` MUST return a string equal to the string `Error::to_json` returns for the `sc_error::Error` it was built from.

### Rationale

Owner words, ANC-008: "We can build Python and typescripts on the new repo, I
would recommend prototyping these as separate modules/tools as part of your
plan and we will move to sc-error repo." sc-error 0.2.0 guidance, strategies
section 8: a Python library returns "either the result or an error value with
code, message, details and hints". A code containing a dot cannot be a Python
attribute, so codes stay text. `class` is a Python keyword, so the attribute
that carries the `class` key is named `class_` (PEP 8 trailing underscore);
the JSON key stays `class` (architect decision, 2026-12-27).

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python test assigns to an attribute of an `ScError` and asserts `AttributeError` is raised.
- [ ] A Python test builds an `ScError` from an error and asserts each of the six attributes equals its document field in that error's sc-error/1 document, with `class_` equal to the `class` key.
- [ ] A Python test asserts `code` of an `ScError` whose code contains a dot is a `str` equal to that code.
- [ ] A Python test asserts `to_json()` equals `Error::to_json` of the source error.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEP-0003: Library failures returned as `ScError` values

**Status:** Active
**Version:** 1.0.0

### Requirement Statement

**MUST statements:**

- A function of `sc-error-py` that meets a library failure MUST return an `ScError` value to its Python caller instead of raising a Python exception.

### Rationale

sc-error 0.2.0 guidance, strategies section 8: "return either the result or
an error value with code, message, details and hints. Do not raise for a
library failure".

### Success Criteria

**Acceptance Criteria:**

- [ ] A Python test calls a function of `sc-error-py` with input that causes a library failure and asserts it returns an `ScError` and raises no exception.

### Related Documents

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

## REQ-SEP-0004: `sc-error-py` is a self-contained module outside the sc-runtime workspace

**Status:** Active
**Version:** 1.4.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27

### Requirement Statement

Added 2026-12-27 (phase-m, architect decision D7; the module record [REQ-SEP-0001](requirements.md) states the crate name, version and dependencies). The sc-runtime workspace is the Cargo workspace that the repository root `Cargo.toml` declares. An sc-runtime crate is a member of that workspace.

**MUST statements:**

- The `crates/sc-error-py` folder of the randlee/sc-error repository MUST hold the requirement records of `sc-error-py` in its own `crates/sc-error-py/docs/` folder.
- `sc-error-py` 0.2.4 MUST be published to crates.io before every sc-runtime crate that depends on it is published.
- The pull-request CI of the randlee/sc-error repository MUST run the tests of `sc-error-py` with `crates/sc-error-py` as the working directory.
- The `crates/sc-error-py/Cargo.toml` manifest MUST declare `version.workspace = true`, as a member of the randlee/sc-error repository's Cargo workspace.


### Rationale

Owner words, ANC-011: "Yes.  Use same version as sc-error 0.2.0". Architect decision D7: the extension modules are outside the sc-runtime workspace, so they are not in its shared-version release and can move to the sc-error repository with their records. crates.io rejects a crate whose dependency is not yet published, so this crate goes first. Amended 2026-12-27 (version 1.1.0, architect decision D33): the module is outside the sc-runtime workspace, so the workspace test run does not reach it; one pull-request workflow, `.github/workflows/sc-error-ext.yml`, runs each extension module's tests from its own folder, and this module's track owns its job in it.

Amended 2026-12-27 (phase-m, decisions D62 and D60): the extension module takes the sc-error release version, 0.2.1, while its `sc-error` dependency floor stays `>=0.2.0`; the module is written in the randlee/sc-error repository, so its paths (`crates/sc-error-py`) are in that repository and its tests run in that repository's pull-request CI, superseding the in-tree location of D7 and the `sc-error-ext.yml` workflow of D33.

Amended 2026-12-27 (version 1.3.0, decision D64): `sc-error-py` is a member of the randlee/sc-error repository's Cargo workspace and takes the workspace version, the sc-error version; it declares `sc-error` through the randlee/sc-error workspace dependency, version 0.2.1, in lockstep with the workspace (decision D65). This supersedes the earlier rule that the module is not a member of a repository-root workspace.

Amended 2026-12-27 (phase-m, architect decision D78): release target 0.2.2.

Amended 2026-12-28 (phase-m, decision D95): release target 0.2.3, all sc-error crates pinned to each other at `=0.2.3`.

Amended 2026-12-28 (decision D100): release target 0.2.4, all sc-error crates pinned to each other at `=0.2.4`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata --no-deps` at the randlee/sc-error repository root lists `sc-error-py` among `workspace_members`, with the same version as `sc-error`.
- [ ] `crates/sc-error-py/docs/requirements.md` exists and holds every `REQ-SEP` record.
- [ ] The crates.io publish time of `sc-error-py` 0.2.4 is earlier than that of every sc-runtime crate whose manifest depends on `sc-error-py`.
- [ ] A randlee/sc-error workflow that runs on `pull_request` has a job step that runs `cargo test` with `working-directory: crates/sc-error-py`, and that job passes on the pull request that adds it.

### Related Documents

**Requirements:**

- REQ-SEP-0001

**External References:**

- [ANC-008](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)
- [ANC-011](https://github.com/randlee/sc-runtime/blob/develop/docs/plans/phase-m/anchors.json)

---

## REQ-SEP-0005: Python result conversion

**Status:** Draft
**Version:** 1.0.0

### Requirement Statement

Source: a Python wheel returns a library failure as an ScError value instead of raising it (decision D67).

**MUST statements:**

- `sc-error-py` MUST expose `pub fn into_py_return<T, E>(result: Result<T, E>, py: Python<'_>) -> PyResult<Py<PyAny>>` where `T: IntoPyObject` and `E: Into<sc_error::Error>`.
- For an `Ok` result, `into_py_return` MUST return the Python object converted from its `T` value.
- For an `Err` result, `into_py_return` MUST return an `ScError` value converted from its `E` value.

**MUST NOT statements:**

- `into_py_return` MUST NOT return a `PyErr` unless construction of the Python object fails.

### Rationale

Python callers receive a successful value or an `ScError` value through one conversion seam.

PyO3 converts `Ok(())` to an empty tuple, unlike a plain `PyResult<()>` pyfunction. A function with nothing to return should map it with `result.map(|()| py.None())` before calling `into_py_return`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile-time test verifies the public function signature and generic bounds.
- [ ] Tests verify the converted value for an `Ok` result and the `ScError` value for an `Err` result.
- [ ] Tests verify that a `PyErr` is returned only when Python object construction fails.

---

## REQ-SEP-0006: Python error assertion helper

**Status:** Draft
**Version:** 1.0.0

### Requirement Statement

Source: a Python wheel returns a library failure as an ScError value instead of raising it (decision D67).

**MUST statements:**

- `sc-error-py` MUST expose `sc_error.assert_sc_error` in its Python module if and only if the Cargo feature `testing` is enabled.
- `assert_sc_error(obj, code, class_)` MUST treat `obj` as a match if and only if it is an `sc_error.ScError` instance whose `(code, class_)` pair equals the `(code, class_)` arguments as exact strings.
- When `obj` is a match, `assert_sc_error` MUST return Python `None`.
- When `obj` is not a match, `assert_sc_error` MUST raise `AssertionError` with a message naming each failed check (type, code, class) and its expected and actual values; for a type mismatch, the actual value is the actual type name with `obj`'s `repr`.

### Rationale

The wheel tests use this helper to check the type, code, and class of a returned error. Tests check message, hints, and details separately with plain assertions.

### Success Criteria

**Acceptance Criteria:**

- [ ] With the `testing` feature disabled, the Python module does not register `assert_sc_error`; with it enabled, the module registers it.
- [ ] A Python test supplies an `sc_error.ScError` whose `code` and `class_` exactly match the requested strings, and verifies the helper returns `None`.
- [ ] Python tests independently mismatch the type, code, and class, and verify `AssertionError` names each failed check with its expected and actual values, including the actual type name and object `repr` for a type mismatch.
- [ ] A Python test mismatches code and class together and verifies both failed checks appear in the exception message.
