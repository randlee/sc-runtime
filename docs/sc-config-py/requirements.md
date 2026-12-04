# `sc-config-py` Requirements

**ID Range:** REQ-CFGPY-0001 through REQ-CFGPY-0002; NFR-CFGPY-0001. Decisions: [ADR-CFGPY-0001](architecture.md)  
**Status:** Draft  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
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
| NFR-CFGPY-0001 | Non-functional: wheel tags and platforms | Active |

---

## REQ-CFGPY-0001: Every function returns a result value, as Rust returns `Result<T, ConfigError>`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

1. The module exports two functions and nothing else that a caller uses:
   `load_standard(family, products, *, project_root=None, home=None,
   system_dir=None, environment=None, env_prefixes=None, aliases=None,
   accepts=None, defaults=None, flags=None)` over `StandardLayers`
   ([REQ-CFG-0010](../sc-config/requirements.md)), and
   `load_files(files, *, environment=None, env_prefixes=None,
   defaults=None)` over `Layers` with one `FileSource` per entry, each
   `(path, optional: bool)`.
2. Each function returns a plain `dict`, the result value, and does not
   raise for a configuration failure:
   - success: `{"ok": True, "value": <merged value>, "provenance": <rows>}`
   - failure: `{"ok": False, "error": <error value>}`

   The merged value is the `dict`, `list`, `str`, `int`, `float`, `bool`
   or `None` that Python's `json.loads` gives for the merged
   `serde_json::Value`. Each provenance row is `[key_path, kind, name]`
   ([REQ-CFG-0007](../sc-config/requirements.md)).
3. The module defines no class: no result class, no error class and no
   exception type.
4. `environment` is a `dict[str, str]`. When it is `None`, the function
   takes a snapshot of `os.environ` at the call and passes it as the
   explicit environment; Rust never reads the process environment
   ([REQ-CFG-0006](../sc-config/requirements.md) item 4).
5. A wrong argument type or shape raises `TypeError` or `ValueError`
   before loading. These are programming errors, not configuration
   failures.
6. `defaults` and `flags` take any value `json.dumps` accepts. The binding
   moves values across the boundary as JSON text, using Python's `json`
   module and `serde_json`; it has no value-conversion code of its own.
7. The binding has no cargo feature, and one wheel is built per platform.
   No build of the wheel contains code that exists only for tests.
8. The wheel ships `py.typed` and a stub that types both functions and
   the result value.

### Rationale

Owner rulings, 2026-11-28 and 2026-11-29: the wheel returns what Rust
returns, `Result<T, E>`, as a value. The wheel exists to give Python an
easy, tested way to call the Rust code; it must not add a layer of code
that needs its own infrastructure. The result value has the same shape as
the one the sc-decidr wheel returns (`crates/sc-agent-py` in sc-agent), so
a Python caller handles both wheels the same way.

### Success Criteria

Python tests use `unittest`, run against the built wheel in a virtual
environment where `import yaml` fails.

1. A project folder holding `.sc/plan-anchor.yaml`, a
   `.sc/plan-anchor.local.yaml` and `environment={"PLAN_ANCHOR_X": "1"}`
   with prefix `PLAN_ANCHOR_` returns `ok` true, with the local file over
   the project file, `x` = `1`, and provenance naming each source.
2. A malformed file returns `ok` false with error `code` `CFG.PARSE`,
   without raising.
3. With `environment=None` and a variable set in `os.environ` before the
   call, that variable is applied; changing `os.environ` after the call
   does not change the returned value.
4. Passing an `int` as `family` raises `TypeError`.
5. Inspection: `crates/sc-config-py/Cargo.toml` has no `[features]` entry
   other than `default = []`, and `crates/sc-config-py/src` contains no
   `#[pyclass]` and no `create_exception!`.
6. `pyright --strict` passes on a typed example that calls both functions
   and reads both forms of the result value.
7. `load_files` with a required file that is absent returns `ok` false
   with `code` `CFG.MISSING_DEFAULT`; with the same file marked optional
   it returns `ok` true.
8. With no file, `defaults` holding a nested object, a list, a float, a
   `bool` and `None` comes back equal in `value`, and each provenance row
   is a list `[key_path, kind, name]` whose `key_path` is a list of `str`.
9. One test per keyword argument of `load_standard` and `load_files`
   sets it and observes its effect on the result.
10. A `defaults` value that `json.dumps` rejects raises `TypeError` or
    `ValueError` and no load runs.

---

## REQ-CFGPY-0002: The error value is the Rust error's own code and text

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

1. The error value is a `dict` with these keys, each read from the Rust
   `ConfigError` ([REQ-CFG-0004](../sc-config/requirements.md),
   [REQ-CFG-0009](../sc-config/requirements.md)):

   | Key | Value |
   |---|---|
   | `code` | the stable code, for example `CFG.PARSE` |
   | `message` | the `Display` text |
   | `recovery` | the recovery step |
2. The binding contains no code for a single variant. A variant added to
   `ConfigError` later reaches Python with no change to the binding.
3. A key may be added to the error value later. A caller MUST ignore keys
   it does not know.

### Rationale

The Rust error already carries a stable code, a message that names the
file, line or variable at fault, and a recovery step
([ADR-CFG-0001](../sc-config/architecture.md)). Passing those through
keeps one source for them. A caller branches on `code`.

### Success Criteria

1. Python tests trigger a missing required file, a malformed file, two
   files for one stem and an invalid family name, and assert `code`,
   that `message` names the path or name at fault, and that `recovery`
   is not empty.
2. Inspection: `crates/sc-config-py/src` names no `ConfigError` variant.

---

## NFR-CFGPY-0001: Wheel tags and platforms

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

1. Wheels are built with maturin against PyO3 `abi3-py311` and tagged
   `cp311-abi3`.
2. One wheel per platform: `manylinux_2_28_x86_64`,
   `manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`,
   `win_amd64`, `win_arm64`, plus an sdist.
3. The wheel enables `sc-config`'s `yaml` and `toml` features.
4. Asset names are `sc_config_py-<version>-cp311-abi3-<platform>.whl`,
   published with a `checksums.txt` of SHA-256 lines, so the
   checksum-verified install used by plan-anchor's
   `install_sc_decidr_ci.py` works unchanged apart from the names.
5. The crate is `publish = false`; it reaches users only as a wheel.
6. The `[dependencies]` table of `crates/sc-config-py/Cargo.toml` contains
   exactly `sc-config`, `pyo3` and `serde_json`
   ([REQ-RUN-0005](../requirements.md) item 4).

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern.

### Success Criteria

1. The release workflow produces exactly the six wheels and the sdist,
   with the names in item 4.
2. Each wheel installs with `pip install --no-index` on its platform and
   `import sc_config` loads a YAML file there.
