# sc-config for Python

Load JSON, YAML and TOML through the synchronous Rust `sc-config` engine. No
PyYAML is required. The package requires Python 3.11 or newer.

```python
import sc_config

result = sc_config.load_standard(
    "sc", ["plan-anchor"], project_root=".", env_prefixes=["PLAN_ANCHOR_"]
)
if result.is_ok():
    config = result.value
    sources = result.provenance
else:
    diagnostic = result.error
    print(diagnostic.kind, diagnostic.code, diagnostic.recovery, str(diagnostic))
```

`load_standard` fills system, user, project, local and environment slots using
the supplied context. `defaults` is below those slots and `flags` is above them.
`aliases` maps variable names to lists of key segments; `accepts` maps product
names to lists of accepted key paths. Environment prefixes apply in list order.
Applied environment and alias key paths accept at most 64 segments, reusing
the nesting figure in [REQ-CFG-0012 item 9](../../docs/sc-config/requirements.md#req-cfg-0012-yaml-and-toml-input-limits-and-typed-errors).
Longer paths return `Override` / `CFG.OVERRIDE` with the variable name.
Paths accept strings and `os.PathLike` objects. `environment=None` snapshots
`os.environ` at the call; an explicit dictionary is the only environment used.

`load_files([(path, optional), ...], environment=None, env_prefixes=None,
defaults=None)` uses the given order. Configuration failures return `Result`:
`is_ok()`, `is_err()`, `value`, `error` and `provenance`. Provenance rows are
`(tuple_of_key_segments, kind, name)`. Inapplicable value/error properties are
`None`. `unwrap()` returns the value, or raises `ConfigError` whose `error`
attribute is the same diagnostic object. Wrong argument types and non-JSON or
cyclic input shapes raise programming errors before loading.

Error kinds and fields mirror Rust, including `name` and the underlying
`OSError` on read errors. `ERROR_VARIANTS` is generated from the dependency's
Rust enum when building; the Python tests compare it to their kind coverage.
`Error.recovery` is the Rust recovery step for the failure, the same text that
ends `str(error)`. A Rust variant this wheel does not list yet becomes
`Internal`/`CFGPY.INTERNAL` and keeps its Rust `str` and `recovery`. Panics
inside the binding are caught and also become `Internal`; only they have a
`recovery` of `None`.

## Building and testing

From the repository root, with maturin 1.14.1 or newer installed:

```sh
just test sc-config-py-wheel
```

This one recipe is the validation command for the crate. It builds the
production wheel into `target/sc-config-py-wheel/dist/` and a second wheel with
`--features test-hooks` into `target/sc-config-py-wheel/test-dist/`, installs
them in a fresh virtual environment without PyYAML, and runs
`tests/check_production.py`, pyright and the Python tests. CI calls the same
recipe on every platform.
It also rebuilds a source archive outside the checkout and runs the production
checks in a separate fresh virtual environment, verifying that the rebuilt
wheel retains its typing files.

The Python tests need the test-hooks wheel: it adds native fault injection to
test actual panic containment and diagnostic translation for variants the
public JSON-valued loader cannot produce. Running `python -m unittest` against
a production wheel fails those tests. The test-hooks wheel is for tests only
and is never uploaded as a production artifact; `tests/check_production.py`
verifies the hooks are absent from the production wheel. The stub and typing
marker ship in the wheel.

To build only a production wheel, run `maturin build --release -m
crates/sc-config-py/Cargo.toml`.
