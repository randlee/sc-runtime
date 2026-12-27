# `sc-config-py` Requirements

**ID Range:** REQ-CFGPY-0001 through REQ-CFGPY-0007; NFR-CFGPY-0001 through NFR-CFGPY-0003. Decisions: [ADR-CFGPY-0001](architecture.md)
**Status:** Draft  
**Created:** 2026-11-28  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

---

Requirements for `crates/sc-config-py`, the PyO3 binding that ships
`sc-config` to Python as the `sc-config-py` wheel (import name `sc_config`).
The Rust behaviour it exposes is specified in
[`../sc-config/requirements.md`](../sc-config/requirements.md). Entries follow
the same templates and status rules as that document: only **Status: Active**
ids are binding.

## Purpose

Python tools on sc-runtime and sc-agent (plan-anchor, judge-jev) load their
`.sc/` settings through `sc-config`, getting layering, environment overrides,
provenance and coded errors without PyYAML or a tool-specific loader
(GitHub #165).

## ID Ranges

| Range | Area | Status |
|---|---|---|
| REQ-CFGPY-0001 through REQ-CFGPY-0002 | Requirements | Active |
| REQ-CFGPY-0003 | Requirements: `write_file` (GitHub #419) | Active |
| REQ-CFGPY-0004 through REQ-CFGPY-0007 | Requirements: split from REQ-CFGPY-0001 | Active |
| NFR-CFGPY-0001 through NFR-CFGPY-0003 | Non-functional: wheel build, platforms, crate settings (split phase-m D25) | Active |

---

## REQ-CFGPY-0001: Three functions; each load function returns a result value, as Rust returns `Result<T, ConfigError>`

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The `sc_config` module MUST export exactly the functions `load_standard`, `load_files` and `write_file` for callers.
- On success, each load function MUST return `{"ok": True, "value": <merged value>, "provenance": <rows>}`.
- On a configuration failure, each load function MUST return `{"ok": False, "error": <ScError>}`.

**MUST NOT statements:**

- A load function MUST NOT raise for a configuration failure.

### Rationale

Owner rulings, 2026-11-28 and 2026-11-29: the wheel returns what Rust
returns, `Result<T, E>`, as a value. The wheel exists to give Python an
easy, tested way to call the Rust code; it must not add a layer of code
that needs its own infrastructure. The result value has the same shape as
the one the sc-decidr wheel returns (`crates/sc-agent-py` in sc-agent), so
a Python caller handles both wheels the same way. The failure is an sc-error-py
`ScError` value (REQ-SEP-0002, REQ-SEP-0003), read through its attributes
(`code`, `class_`, `severity`, `message`, `details`, `hints`), in place of the
binding's own error dict (phase-m ANC-006, ANC-008).

The load functions are `load_standard(family, products, *,
project_root=None, home=None, system_dir=None, environment=None,
env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None)`
over `StandardLayers` ([REQ-CFG-0010](../sc-config/requirements.md)), and
`load_files(files, *, environment=None, env_prefixes=None, defaults=None)`
over `Layers` with one `FileSource` per entry, each `(path, optional:
bool)`. `write_file` is [REQ-CFGPY-0003](requirements.md), added by owner
ruling 2026-12-10 (GitHub #419; architect ruling allows the third
function). Repaired 2026-12-10 into one statement per obligation and split;
the obligations are otherwise unchanged and now sit in
[REQ-CFGPY-0004](requirements.md) through [REQ-CFGPY-0007](requirements.md).

### Success Criteria

Python tests use `unittest`, run against the built wheel in a virtual
environment where `import yaml` fails.

**Acceptance Criteria:**

- [ ] A project folder holding `.sc/plan-anchor.yaml`, a `.sc/plan-anchor.local.yaml` and `environment={"PLAN_ANCHOR_X": "1"}` with prefix `PLAN_ANCHOR_` returns `ok` true, with the local file over the project file, `x` = `1`, and provenance naming each source.
- [ ] A malformed file returns `ok` false with error `code` `CFG.PARSE`, without raising.
- [ ] `load_files` with a required file that is absent returns `ok` false with `code` `CFG.MISSING_DEFAULT`; with the same file marked optional it returns `ok` true.
- [ ] `dir(sc_config)` lists no public name other than `load_standard`, `load_files` and `write_file`.
- [ ] Inspection: `crates/sc-config-py/Cargo.toml` has no `[features]` entry other than `default = []`, and `crates/sc-config-py/src` contains no `#[pyclass]` and no `create_exception!`.

---

## REQ-CFGPY-0003: `sc_config.write_file` writes as Rust does

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `sc_config.write_file` MUST write the same file that `sc_config::write_file` writes for the same `path` and `value`.
- `sc_config.write_file` MUST write the keys of each Python `dict` in `value` in that `dict`'s order.
- When writing fails, `sc_config.write_file` MUST report the error as the load functions of sc-config-py report a configuration failure.

### Rationale

Owner ruling, 2026-12-10 (GitHub #419): Python tools write configuration through the same Rust code, `sc_config.write_file(path, value)`. Architect ruling, 2026-12-10: errors are reported the way the load functions report them, as `{"ok": False, "error": <ScError>}` with an sc-error-py `ScError` ([REQ-CFGPY-0001](requirements.md), [REQ-CFGPY-0002](requirements.md)), not raised. Moved from REQ-CFG-0017, which is withdrawn.

### Success Criteria

**Acceptance Criteria:**

- [ ] For one `dict` written to `.json`, `.yaml` and `.toml` paths by Python and by Rust, each pair of files is byte-identical.
- [ ] A `dict` built with keys `b`, `a` is written with `b` first.
- [ ] `sc_config.write_file("a.toml", {"x": None})` returns `ok` false with error `code` `CFG.WRITE`, without raising.

---

## REQ-CFGPY-0004: Values cross the boundary as JSON

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The merged value MUST be the value that Python's `json.loads` gives for the merged `serde_json::Value`.
- Each provenance row MUST be a list `[key_path, kind, name]`.
- The binding MUST move values across the boundary as JSON text, using Python's `json` module and `serde_json`.

**MUST NOT statements:**

- The binding MUST NOT contain value-conversion code of its own.

### Rationale

Split from REQ-CFGPY-0001 on 2026-12-10; the obligations are unchanged.
Python's `json` module and `serde_json` already convert values. Provenance
rows are those of [REQ-CFG-0007](../sc-config/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] With no file, `defaults` holding a nested object, a list, a float, a `bool` and `None` comes back equal in `value`, and each provenance row is a list `[key_path, kind, name]` whose `key_path` is a list of `str`.

---

## REQ-CFGPY-0005: Load function arguments

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- When `environment` is `None`, each load function MUST pass a snapshot of `os.environ`, taken at the call, as the environment.
- A load function MUST raise `TypeError` or `ValueError` before loading when an argument has the wrong type or shape.
- `defaults` and `flags` MUST accept any value that `json.dumps` accepts.

### Rationale

Split from REQ-CFGPY-0001 on 2026-12-10; the obligations are unchanged.
`environment` is a `dict[str, str]`; Rust never reads the process
environment ([REQ-CFG-0006](../sc-config/requirements.md) item 4). A wrong
argument is a programming error, not a configuration failure.

### Success Criteria

**Acceptance Criteria:**

- [ ] With `environment=None` and a variable set in `os.environ` before the call, that variable is applied; changing `os.environ` after the call does not change the returned value.
- [ ] Passing an `int` as `family` raises `TypeError`.
- [ ] A `defaults` value that `json.dumps` rejects raises `TypeError` or `ValueError` and no load runs.
- [ ] One test per keyword argument of `load_standard` and `load_files` sets it and observes its effect on the result.

---

## REQ-CFGPY-0006: No classes; a typed stub

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The wheel MUST ship `py.typed`.
- The wheel MUST ship a stub that types the public API of the `sc_config` module.

**MUST NOT statements:**

- The `sc_config` module MUST NOT define a class.

### Rationale

Split from REQ-CFGPY-0001 on 2026-12-10; the obligations are unchanged
apart from the stub covering `write_file`. No class means no result class,
no error class and no exception type.

### Success Criteria

**Acceptance Criteria:**

- [ ] `pyright --strict` passes on a typed example that calls the three functions and reads both forms of the result value.
- [ ] Inspection: `crates/sc-config-py/src` contains no `#[pyclass]` and no `create_exception!`.

---

## REQ-CFGPY-0007: One build of the wheel

**Status:** Active
**Version:** 1.0.1
**Created:** 2026-12-10
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `crates/sc-config-py/Cargo.toml` MUST declare no Cargo feature other than `default = []`.
- The build MUST produce one wheel per platform.

**MUST NOT statements:**

- The wheel MUST NOT contain code that exists only for tests.

### Rationale

Split from REQ-CFGPY-0001 on 2026-12-10; the obligations are unchanged.
The platforms are those of [NFR-CFGPY-0002](requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection: `crates/sc-config-py/Cargo.toml` has no `[features]` entry other than `default = []`.
- [ ] Inspection: no file under `crates/sc-config-py/src` is gated on `cfg(test)` or a test-only feature.

---

## REQ-CFGPY-0002: The error value is an sc-error-py `ScError` carrying the Rust error's code and text

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27

### Requirement Statement

**MUST statements:**

- The `error` of a failure result MUST be the sc-error-py `ScError` built from the `sc_error::Error` of the Rust failure.

**MUST NOT statements:**

- The binding MUST NOT contain code for a single `ConfigError` variant.

### Rationale

The error value is sc-error-py's frozen `ScError` (REQ-SEP-0002), returned as a
value rather than raised (REQ-SEP-0003). Its attributes `code`, `class_`,
`severity`, `message`, `details` and `hints` carry the same-named fields of the
error's sc-error/1 document (`class_` holds the key `class`), so sc-config-py has
no error dict of its own (phase-m ANC-006, ANC-008). The Rust error already
carries a stable code and a message that names the file, line or variable at
fault ([REQ-CFG-0004](../sc-config/requirements.md),
[REQ-CFG-0009](../sc-config/requirements.md),
[ADR-CFG-0001](../sc-config/architecture.md)); passing it through keeps one
source for them. With no per-variant code, a variant added to `ConfigError`
later reaches Python with no change to the binding. A caller branches on `code`.
Version 2.0.0 replaces the `code`/`message`/`recovery` dict of 1.0.0.

### Success Criteria

**Acceptance Criteria:**

- [ ] Python tests trigger a missing required file, a malformed file, two files for one stem and an invalid family name, and assert that `error` is an `ScError`, its `code`, that `message` names the path or name at fault, and that `class_` and `severity` are not empty.
- [ ] Inspection: `crates/sc-config-py/src` names no `ConfigError` variant.

---

## NFR-CFGPY-0001: Wheel build and tags

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-11-29  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D25): the platform set and asset
names moved to [NFR-CFGPY-0002](requirements.md), and `publish = false` and
the dependency table to [NFR-CFGPY-0003](requirements.md).

**MUST statements:**

- Each wheel MUST be built with maturin against PyO3 `abi3-py311`.
- Each wheel MUST carry the tag `cp311-abi3`.
- The wheel build MUST enable the `yaml` and `toml` cargo features of `sc-config`.

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern, and one abi3 wheel serves every CPython
from 3.11.

### Success Criteria

**Acceptance Criteria:**

- [ ] Every wheel the release workflow produces has a file name containing `cp311-abi3`.
- [ ] On each platform, `pip install --no-index <wheel>` succeeds and `import sc_config` loads a YAML file and a TOML file.

---

## NFR-CFGPY-0002: Wheel platforms and release asset names

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [NFR-CFGPY-0001](requirements.md) items 2 and 4
(owner, phase-m, decision D25). The platforms are `manylinux_2_28_x86_64`,
`manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`,
`win_amd64` and `win_arm64`.

**MUST statements:**

- A release MUST publish one wheel for each of the six listed platforms and one sdist.
- Each wheel asset MUST be named `sc_config_py-<version>-cp311-abi3-<platform>.whl`.
- A release MUST publish `checksums.txt` holding one SHA-256 line per asset.

### Rationale

The names and checksum file let the checksum-verified install used by
plan-anchor's `install_sc_decidr_ci.py` work unchanged apart from the names.

### Success Criteria

**Acceptance Criteria:**

- [ ] The release workflow produces exactly the six wheels and the sdist, with the names above.
- [ ] `sha256sum -c checksums.txt` passes over the downloaded assets.

---

## NFR-CFGPY-0003: `sc-config-py` is unpublished and has a fixed dependency table

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [NFR-CFGPY-0001](requirements.md) items 5 and 6
(owner, phase-m, decision D25). `sc-error-py` builds the `ScError` error value
([REQ-CFGPY-0002](requirements.md)) from the `sc-error` error (decision D12);
the workspace edges are owned by [REQ-RUN-0005](../requirements.md).

**MUST statements:**

- `crates/sc-config-py/Cargo.toml` MUST set `publish = false`.
- The `[dependencies]` table of `crates/sc-config-py/Cargo.toml` MUST contain exactly `sc-config`, `sc-error`, `sc-error-py`, `pyo3` and `serde_json`.

### Rationale

The crate reaches users only as a wheel. A fixed table keeps the binding thin
(ADR-CFGPY-0001).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-config-py/Cargo.toml` finds `publish = false` and exactly those five keys under `[dependencies]`.

