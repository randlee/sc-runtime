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

Definitions: The binding is the crate `crates/sc-config-py`. The wheel is the built Python package of the binding. The module is the Python module of the binding. The two functions are `load_standard` and `load_files`. The called function is the one of the two functions that a caller calls. The result value is the value that each of the two functions returns. A load is one run of the Rust `sc-config` code that a called function starts. A configuration failure is a load that Rust ends with a `ConfigError`. Success is a load that ends with no configuration failure, and failure is a load that ends with a configuration failure. The error value is what a failure result value holds under the key `error`. The merged `serde_json::Value` is the value that the Rust load gives after it merges the layers. The merged value is what a success result value holds under the key `value`. A provenance row is one row of the provenance that [REQ-CFG-0007](../sc-config/requirements.md) covers. `StandardLayers` is the stack that products use, with one layer order ([REQ-CFG-0010](../sc-config/requirements.md)). `Layers` is the `sc-config` stack of layer sources that [REQ-CFG-0010](../sc-config/requirements.md) names. `FileSource` is the `sc-config` source that reads one file ([REQ-CFG-0006](../sc-config/requirements.md)). An entry is one item of the argument `files` of `load_files`. `environment` and `defaults` are arguments of the two functions and `flags` is an argument of `load_standard`, as the two signatures show. The explicit environment is the list of variables that the caller of `sc-config` supplies ([REQ-CFG-0006](../sc-config/requirements.md), the bullets on the prefix and the explicit environment of `EnvSource`). The boundary is the boundary between Python and Rust.

The two forms of the result value are success: `{"ok": True, "value": <merged value>, "provenance": <rows>}` and failure: `{"ok": False, "error": <error value>}`.

Rust never reads the process environment ([REQ-CFG-0006](../sc-config/requirements.md), the bullets on the prefix and the explicit environment of `EnvSource`).

About a wrong argument type or shape: These are programming errors, not configuration failures.

**MUST statements:**

- The module MUST export the function `load_standard(family, products, *, project_root=None, home=None, system_dir=None, environment=None, env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None)`.
- The function `load_standard` MUST load over `StandardLayers` ([REQ-CFG-0010](../sc-config/requirements.md)).
- The module MUST export the function `load_files(files, *, environment=None, env_prefixes=None, defaults=None)`.
- The function `load_files` MUST load over `Layers`.
- The `Layers` that the function `load_files` loads over MUST have one `FileSource` per entry.
- Each entry MUST be `(path, optional: bool)`.
- Each of the two functions MUST return the result value as a plain `dict`.
- On success, the result value MUST hold `True` under the key `ok`.
- On success, the result value MUST hold the merged value under the key `value`.
- On success, the result value MUST hold the provenance rows under the key `provenance`.
- On failure, the result value MUST hold `False` under the key `ok`.
- On failure, the result value MUST hold the error value under the key `error`.
- The merged value MUST be the `dict`, `list`, `str`, `int`, `float`, `bool` or `None` that Python's `json.loads` gives for the merged `serde_json::Value`.
- Each provenance row MUST be `[key_path, kind, name]` ([REQ-CFG-0007](../sc-config/requirements.md)).
- The argument `environment` MUST be a `dict[str, str]` or `None`.
- When `environment` is `None`, the called function MUST take a snapshot of `os.environ` at the call.
- When `environment` is `None`, the called function MUST pass the snapshot of `os.environ` as the explicit environment.
- When an argument has a wrong type or shape, before loading the called function MUST raise `TypeError` or `ValueError`.
- The argument `defaults` MUST take any value that `json.dumps` accepts.
- The argument `flags` MUST take any value that `json.dumps` accepts.
- The binding MUST move values across the boundary as JSON text.
- The binding MUST use Python's `json` module to move values across the boundary.
- The binding MUST use `serde_json` to move values across the boundary.
- One wheel MUST be built per platform.
- The wheel MUST ship `py.typed`.
- The wheel MUST ship a stub.
- The stub that the wheel ships MUST type both functions.
- The stub that the wheel ships MUST type the result value.

**MUST NOT statements:**

- The module MUST NOT export anything that a caller uses other than `load_standard` and `load_files`.
- Each of the two functions MUST NOT raise for a configuration failure.
- The module MUST NOT define any class, which includes a result class, an error class and an exception type.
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

Definitions: The error value is the value under the key `error` of the failure result `{"ok": False, "error": <error value>}` that a function of the module returns ([REQ-CFGPY-0001](requirements.md)). The binding is `crates/sc-config-py`, the PyO3 binding that ships `sc-config` to Python. `ConfigError` is the public error enum of the `sc-config` crate ([REQ-CFG-0004](../sc-config/requirements.md)) and that crate's only error type ([REQ-CFG-0009](../sc-config/requirements.md)). A variant is one case of the `ConfigError` enum. The stable code is the code that the error inventory in [ADR-CFG-0001](../sc-config/architecture.md) gives a `ConfigError` variant ([REQ-CFG-0004](../sc-config/requirements.md), [REQ-CFG-0009](../sc-config/requirements.md)). The `Display` text is the text that the `std::fmt::Display` implementation of `ConfigError` gives ([REQ-CFG-0004](../sc-config/requirements.md)). The recovery step is the recovery step that the error inventory in [ADR-CFG-0001](../sc-config/architecture.md) gives a `ConfigError` variant ([REQ-CFG-0004](../sc-config/requirements.md), [REQ-CFG-0009](../sc-config/requirements.md)).

An example of the stable code is `CFG.PARSE`.

A key may be added to the error value later.

**MUST statements:**

- The error value MUST be a `dict`.
- The value of the key `code` of the error value MUST be the stable code read from the Rust `ConfigError`.
- The value of the key `message` of the error value MUST be the `Display` text read from the Rust `ConfigError`.
- The value of the key `recovery` of the error value MUST be the recovery step read from the Rust `ConfigError`.
- A variant added to `ConfigError` later MUST reach Python with no change to the binding.
- A caller MUST ignore keys of the error value that the caller does not know.

**MUST NOT statements:**

- The binding MUST NOT contain code for a single variant of `ConfigError`.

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

Definitions: The crate `sc-config-py` is `crates/sc-config-py`, the PyO3 binding that ships `sc-config` to Python. The wheel is the `sc-config` wheel (import name `sc_config`) that is built from the crate `sc-config-py`. `sc-config` is the Rust crate whose behaviour the wheel exposes ([`../sc-config/requirements.md`](../sc-config/requirements.md)). A platform is one of `manylinux_2_28_x86_64`, `manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`, `win_amd64` and `win_arm64`. An asset name is the file name under which a wheel is published. The `[dependencies]` table is the `[dependencies]` table of `crates/sc-config-py/Cargo.toml`.

The asset names and the `checksums.txt` of SHA-256 lines are as stated so the checksum-verified install used by plan-anchor's `install_sc_decidr_ci.py` works unchanged apart from the names.

The crate `sc-config-py` reaches users only as a wheel.

**MUST statements:**

- Each wheel MUST be built with maturin.
- Each wheel MUST be built against PyO3 `abi3-py311`.
- Each wheel MUST be tagged `cp311-abi3`.
- One wheel MUST be built for the platform `manylinux_2_28_x86_64`.
- One wheel MUST be built for the platform `manylinux_2_28_aarch64`.
- One wheel MUST be built for the platform `macosx_11_0_x86_64`.
- One wheel MUST be built for the platform `macosx_11_0_arm64`.
- One wheel MUST be built for the platform `win_amd64`.
- One wheel MUST be built for the platform `win_arm64`.
- An sdist MUST be built.
- The wheel MUST enable the `yaml` feature of `sc-config`.
- The wheel MUST enable the `toml` feature of `sc-config`.
- The asset name of each wheel MUST be `sc_config-<version>-cp311-abi3-<platform>.whl`.
- The wheels MUST be published with a `checksums.txt` file.
- The published `checksums.txt` file MUST be made of SHA-256 lines.
- The crate `sc-config-py` MUST be `publish = false`.
- The `[dependencies]` table MUST contain `sc-config` ([REQ-RUN-0005](../requirements.md) item 4).
- The `[dependencies]` table MUST contain `pyo3` ([REQ-RUN-0005](../requirements.md) item 4).
- The `[dependencies]` table MUST contain `serde_json` ([REQ-RUN-0005](../requirements.md) item 4).

**MUST NOT statements:**

- The `[dependencies]` table MUST NOT contain any entry other than `sc-config`, `pyo3` and `serde_json` ([REQ-RUN-0005](../requirements.md) item 4).

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern.

### Success Criteria

1. The release workflow produces exactly the six wheels and the sdist,
   with the names in the bullets on the asset name and `checksums.txt`.
2. Each wheel installs with `pip install --no-index` on its platform and
   `import sc_config` loads a YAML file there.
