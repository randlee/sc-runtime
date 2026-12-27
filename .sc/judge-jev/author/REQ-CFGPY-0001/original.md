## REQ-CFGPY-0001: Three functions; each load function returns a result value, as Rust returns `Result<T, ConfigError>`

**Status:** Active
**Version:** 2.0.0
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The `sc_config` module MUST export exactly the functions `load_standard`, `load_files` and `write_file` for callers.
- On success, each load function MUST return `{"ok": True, "value": <merged value>, "provenance": <rows>}`.
- On a configuration failure, each load function MUST return `{"ok": False, "error": <error value>}`.

**MUST NOT statements:**

- A load function MUST NOT raise for a configuration failure.

### Rationale

Owner rulings, 2026-11-28 and 2026-11-29: the wheel returns what Rust
returns, `Result<T, E>`, as a value. The wheel exists to give Python an
easy, tested way to call the Rust code; it must not add a layer of code
that needs its own infrastructure. The result value has the same shape as
the one the sc-decidr wheel returns (`crates/sc-agent-py` in sc-agent), so
a Python caller handles both wheels the same way.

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

