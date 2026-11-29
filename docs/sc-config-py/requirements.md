# `sc-config-py` Requirements

**ID Range:** REQ-CFGPY-0001 through REQ-CFGPY-0002; NFR-CFGPY-0001  
**Status:** Draft  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-28  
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
provenance and typed errors without PyYAML or a tool-specific loader
(GitHub #165).

## ID Ranges

| Range | Area | Status |
|---|---|---|
| REQ-CFGPY-0001 through REQ-CFGPY-0002 | Requirements | Approved Phase E target |
| NFR-CFGPY-0001 | Non-functional: wheel tags and platforms | Approved Phase E target |

---

## REQ-CFGPY-0001: Results are values, mirroring `Result<T, ConfigError>`

**Status:** Approved Phase E target, 2026-11-28; implementation planned in e-2  

### Requirement Statement

1. The module exports `load_standard(family, products, *, project_root=None,
   home=None, system_dir=None, environment=None, env_prefixes=None,
   aliases=None, accepts=None, defaults=None, flags=None)` over
   `StandardLayers` ([REQ-CFG-0010](../sc-config/requirements.md)), and
   `load_files(files, *, environment=None, env_prefixes=None,
   defaults=None)` over `Layers` with one `FileSource` per entry, each
   `(path, optional: bool)`.
2. Both return a `Result` object, never raise for a configuration failure.
   `Result.is_ok()` and `Result.is_err()` are booleans. On success
   `.value` is the merged value as `dict`, `list`, `str`, `int`, `float`,
   `bool` or `None`, and `.provenance` is a list of
   `(key_path: tuple[str, ...], kind: str, name: str)` rows
   ([REQ-CFG-0007](../sc-config/requirements.md)). On failure `.error` is an
   `Error` object. Reading `.value` on a failure, or `.error` on a success,
   returns `None`.
3. `Result.unwrap()` returns `.value` or raises `sc_config.ConfigError`,
   whose `.error` attribute is the `Error` object. It is the only raising
   path for a configuration failure.
4. `environment` is a `dict[str, str]`. When it is `None`, the entry point
   takes a snapshot of `os.environ` at the call and passes it as the
   explicit environment; Rust never reads the process environment
   ([REQ-CFG-0006](../sc-config/requirements.md) item 4).
5. A wrong argument type or shape raises `TypeError` or `ValueError`
   before loading. These are programming errors, not configuration
   failures.
6. A Rust panic inside a call is caught at the binding boundary and
   returned as an `Error` with kind `Internal` and code `CFGPY.INTERNAL`;
   it never surfaces as `pyo3_runtime.PanicException`
   ([NFR-CFG-0001](../sc-config/requirements.md)).
7. The wheel ships `sc_config.pyi` and `py.typed`, typing every export.

### Rationale

Owner ruling 2026-11-28: "typed errors as values" means following Rust's
`Result<T, E>`. A Python caller branches on the result as a Rust caller
matches on it.

### Success Criteria

Python tests use `unittest`, run against the built wheel in a virtual
environment where `import yaml` fails.

1. A project folder holding `.sc/plan-anchor.yaml`, a
   `.sc/plan-anchor.local.yaml` and `environment={"PLAN_ANCHOR_X": "1"}`
   with prefix `PLAN_ANCHOR_` resolve with the local file over the project
   file and `x` = `1`, and provenance names each source.
2. A malformed file returns `is_err()` with kind `Parse`, without raising;
   `unwrap()` on it raises `sc_config.ConfigError`.
3. With `environment=None` and a variable set in `os.environ` before the
   call, that variable is applied; changing `os.environ` after the call
   does not change the returned value.
4. Passing an `int` as `family` raises `TypeError`.
5. A test-only build hook that panics returns kind `Internal`.
6. `pyright --strict` passes on a typed example using every export.

---

## REQ-CFGPY-0002: One Python error kind per `ConfigError` variant

**Status:** Approved Phase E target, 2026-11-28; implementation planned in e-2  

### Requirement Statement

1. `Error.kind` is the Rust variant name as a string (`MissingDefault`,
   `Read`, `Parse`, `Override`, `Deserialize`, `NonUnicode`,
   `InvalidName`, `UnknownKey`, `SourceFailed`, `AmbiguousFile`,
   `UnsupportedFormat`), plus `Internal` (REQ-CFGPY-0001 item 6).
2. `Error.code` is the variant's stable code from the
   [ADR-CFG-0001](../sc-config/architecture.md) inventory.
3. `Error` exposes each typed field of the variant under the same name
   (`path`, `line`, `column`, `message`, `variable`, `files`, `variables`,
   `key`, `paths`, `extension`, `feature`, `origin`). Paths are `str`.
   Fields the variant does not carry are `None`.
4. `str(error)` is the Rust `Display` text.
5. The single source of the kind list is the Rust constant the binding
   exports, built from `ConfigError` in Rust; item 1 lists its value at
   this release, and the parity test (criterion 2) reads the constant.
6. A variant added later in Rust maps to its own kind; until the binding
   knows it, it maps to `Internal` with the Rust `Display` text, never to a
   crash.

### Rationale

The Rust error contract (REQ-CFG-0004, REQ-CFG-0009) lets callers branch on
the failure without parsing text. Matching names keep the Python and Rust
documentation the same.

### Success Criteria

1. One test per kind in item 1, other than `Internal`, triggers it from
   Python and asserts `kind`, `code` and the carried fields.
2. A parity test lists the Rust variants (from a binding-exported
   constant built from `ConfigError` in Rust) and fails when a variant has
   no Python test.

---

## NFR-CFGPY-0001: Wheel tags and platforms

**Status:** Approved Phase E target, 2026-11-28; implementation planned in e-2 and e-3  

### Requirement Statement

1. Wheels are built with maturin against PyO3 `abi3-py311` and tagged
   `cp311-abi3`.
2. One wheel per platform: `manylinux_2_28_x86_64`,
   `manylinux_2_28_aarch64`, `macosx_11_0_x86_64`, `macosx_11_0_arm64`,
   `win_amd64`, `win_arm64`, plus an sdist.
3. The wheel enables `sc-config`'s `yaml` and `toml` features.
4. Asset names are `sc_config-<version>-cp311-abi3-<platform>.whl`,
   published with a `checksums.txt` of SHA-256 lines, so the
   checksum-verified install used by plan-anchor's
   `install_sc_decidr_ci.py` works unchanged apart from the names.
5. The crate is `publish = false`; it reaches users only as a wheel.

### Rationale

This matches the sc-decidr wheel that plan-anchor already installs, so
consumers reuse one install pattern.

### Success Criteria

1. The release workflow produces exactly the six wheels and the sdist,
   with the names in item 4.
2. Each wheel installs with `pip install --no-index` on its platform and
   `import sc_config` loads a YAML file there.
