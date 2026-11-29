# Requirement: Every function returns a result value, as Rust returns `Result<T, ConfigError>`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFGPY-0001: Every function returns a result value, as Rust returns `Result<T, ConfigError>`

**Status:** Active  

### Requirement Statement

Definitions: The module is the Python module `sc_config`. The binding is the crate `crates/sc-config-py`. The wheel is the `sc-config` wheel, the Python package built from the binding that installs the module. A platform is one of the platforms that [NFR-CFGPY-0001](NFR-CFGPY-0001.md) names. `py.typed` is the empty marker file that tells a Python type checker that a package carries its own type information. A stub is a Python `.pyi` file that holds type annotations and no code. A class is any Python class; a result class, an error class and an exception type are each a class. `StandardLayers`, `Layers` and `FileSource` are public types of the Rust crate `sc-config`. `serde_json` is the Rust crate that reads and writes JSON. A cargo feature is an entry of the `[features]` table of `crates/sc-config-py/Cargo.toml` other than `default = []`. Value-conversion code is code that converts between Python objects and `serde_json::Value`. `load_standard` is the function `load_standard(family, products, *, project_root=None, home=None, system_dir=None, environment=None, env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None)`. `load_files` is the function `load_files(files, *, environment=None, env_prefixes=None, defaults=None)`, where each entry of `files` is `(path, optional: bool)`. A function is `load_standard` or `load_files`. The result value is the plain `dict` that a function returns. The success form of the result value is `{"ok": True, "value": <merged value>, "provenance": <rows>}`. The failure form of the result value is `{"ok": False, "error": <error value>}`. The merged value is the `dict`, `list`, `str`, `int`, `float`, `bool` or `None` that Python's `json.loads` gives for the merged `serde_json::Value`. A provenance row is one entry of `<rows>`.

A wrong argument type or shape is a programming error, not a configuration failure.

**MUST statements:**

- The module MUST export `load_standard`.
- The module MUST export `load_files`.
- `load_standard` MUST load over `StandardLayers` ([REQ-CFG-0010](../../sc-config/requirements.md)).
- `load_files` MUST load over `Layers`.
- `load_files` MUST give `Layers` one `FileSource` per entry of `files`.
- Each function MUST return the result value.
- On success, the result value MUST have the success form.
- On a configuration failure, the result value MUST have the failure form.
- Each provenance row MUST be `[key_path, kind, name]` ([REQ-CFG-0007](../../sc-config/requirements.md)).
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
- Rust MUST NOT read the process environment (the no-environment-read rule of [REQ-CFG-0006](../../sc-config/requirements/REQ-CFG-0006.md)).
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
