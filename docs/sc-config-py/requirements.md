# `sc-config-py` Requirements

**ID Range:** REQ-CFGPY-0001 through REQ-CFGPY-0002; NFR-CFGPY-0001. Decisions: [ADR-CFGPY-0001](architecture.md)  
**Status:** Draft  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Requirements for `crates/sc-config-py`, the PyO3 binding that ships
`sc-config` to Python as the `sc-config` wheel (import name `sc_config`).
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

Definitions: The module is the Python module `sc_config`. The binding is the crate `crates/sc-config-py`. The wheel is the `sc-config` wheel, the Python package built from the binding that installs the module. A platform is one of the platforms that [NFR-CFGPY-0001](requirements.md) names. `py.typed` is the empty marker file that tells a Python type checker that a package carries its own type information. A stub is a Python `.pyi` file that holds type annotations and no code. A class is any Python class; a result class, an error class and an exception type are each a class. `StandardLayers`, `Layers` and `FileSource` are public types of the Rust crate `sc-config`. `serde_json` is the Rust crate that reads and writes JSON. A cargo feature is an entry of the `[features]` table of `crates/sc-config-py/Cargo.toml` other than `default = []`. Value-conversion code is code that converts between Python objects and `serde_json::Value`. `load_standard` is the function `load_standard(family, products, *, project_root=None, home=None, system_dir=None, environment=None, env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None)`. `load_files` is the function `load_files(files, *, environment=None, env_prefixes=None, defaults=None)`, where each entry of `files` is `(path, optional: bool)`. A function is `load_standard` or `load_files`. The result value is the plain `dict` that a function returns. The success form of the result value is `{"ok": True, "value": <merged value>, "provenance": <rows>}`. The failure form of the result value is `{"ok": False, "error": <error value>}`. The merged value is the `dict`, `list`, `str`, `int`, `float`, `bool` or `None` that Python's `json.loads` gives for the merged `serde_json::Value`. A provenance row is one entry of `<rows>`.

A wrong argument type or shape is a programming error, not a configuration failure.

**MUST statements:**

- The module MUST export `load_standard`.
- The module MUST export `load_files`.
- `load_standard` MUST load over `StandardLayers` ([REQ-CFG-0010](../sc-config/requirements.md)).
- `load_files` MUST load over `Layers`.
- `load_files` MUST give `Layers` one `FileSource` per entry of `files`.
- Each function MUST return the result value.
- On success, the result value MUST have the success form.
- On a configuration failure, the result value MUST have the failure form.
- Each provenance row MUST be `[key_path, kind, name]` ([REQ-CFG-0007](../sc-config/requirements.md)).
- `environment` MUST be a `dict[str, str]`.
- When `environment` is `None`, the function MUST take a snapshot of `os.environ` at the call.
- When `environment` is `None`, the function MUST pass the snapshot of `os.environ` as the explicit environment.
- When an argument has a wrong type or shape, the function MUST raise `TypeError` or `ValueError` before loading.
- `defaults` MUST take any value `json.dumps` accepts.
- `flags` MUST take any value `json.dumps` accepts.
- The binding MUST move values across the boundary as JSON text.
- The binding MUST use Python's `json` module to move values across the boundary.
- The binding MUST use `serde_json` to move values across the boundary.
- One wheel MUST be built per platform.
- The wheel MUST ship `py.typed`.
- The wheel MUST ship a stub.
- The stub MUST type `load_standard`.
- The stub MUST type `load_files`.
- The stub MUST type the result value.

**MUST NOT statements:**

- The module MUST NOT export anything else that a caller uses.
- A function MUST NOT raise for a configuration failure.
- The module MUST NOT define a class.
- Rust MUST NOT read the process environment ([REQ-CFG-0006](../sc-config/requirements.md) item 4).
- The binding MUST NOT have value-conversion code of its own.
- The binding MUST NOT have a cargo feature.
- A build of the wheel MUST NOT contain code that exists only for tests.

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

Definitions: The error value is the `<error value>` of the failure form of the result value ([REQ-CFGPY-0001](requirements.md)). The binding is the crate `crates/sc-config-py`. A variant is a variant of the Rust enum `ConfigError`. A caller is Python code that calls `load_standard` or `load_files` ([REQ-CFGPY-0001](requirements.md)).

Key table. Each value is read from the Rust `ConfigError`
([REQ-CFG-0004](../sc-config/requirements.md),
[REQ-CFG-0009](../sc-config/requirements.md)):

| Key | Value |
|---|---|
| `code` | the stable code, for example `CFG.PARSE` |
| `message` | the `Display` text |
| `recovery` | the recovery step |

A key may be added to the error value later.

**MUST statements:**

- The error value MUST be a `dict`.
- The error value MUST have every key of the key table.
- The binding MUST read the value of each key of the key table from the Rust `ConfigError`.
- A variant added to `ConfigError` later MUST reach Python with no change to the binding.
- A caller MUST ignore keys it does not know.

**MUST NOT statements:**

- The binding MUST NOT contain code for a single variant.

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

Definitions: The crate is `crates/sc-config-py`. The wheel is the wheel built from the crate. maturin is the command-line tool that builds Python wheels from a Rust crate. PyO3 is the Rust library `pyo3` for writing Python extension modules. `abi3-py311` is the `pyo3` cargo feature that builds against Python's stable ABI for Python 3.11 and later. An sdist is a Python source distribution, an archive of the source that the wheel is built from. The allowed dependencies are `sc-config`, `pyo3` and `serde_json`. `cp311-abi3` is the wheel tag for CPython 3.11 and later on the stable ABI. An asset is a file attached to the GitHub Release. In an asset name, `<version>` is the version of the wheel and `<platform>` is one of the platforms. `publish = false` is the `[package]` setting in `crates/sc-config-py/Cargo.toml` that stops cargo from publishing the crate to a registry. The platforms are `manylinux_2_28_x86_64`, `manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`, `win_amd64` and `win_arm64`.

The asset names and the checksum file are set so that the checksum-verified
install used by plan-anchor's `install_sc_decidr_ci.py` works unchanged apart
from the names. The crate reaches users only as a wheel.

**MUST statements:**

- Wheels MUST be built with maturin against PyO3 `abi3-py311`.
- Wheels MUST be tagged `cp311-abi3`.
- One wheel MUST be built per platform.
- An sdist MUST be built.
- The wheel MUST enable `sc-config`'s `yaml` feature.
- The wheel MUST enable `sc-config`'s `toml` feature.
- Asset names MUST be `sc_config-<version>-cp311-abi3-<platform>.whl`.
- The assets MUST be published with a `checksums.txt` of SHA-256 lines.
- The crate MUST be `publish = false`.
- The `[dependencies]` table of `crates/sc-config-py/Cargo.toml` MUST contain exactly the allowed dependencies ([REQ-RUN-0005](../requirements.md) item 4).

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern.

### Success Criteria

1. The release workflow produces exactly the six wheels and the sdist,
   with the asset names this record requires.
2. Each wheel installs with `pip install --no-index` on its platform and
   `import sc_config` loads a YAML file there.
