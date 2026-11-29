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
    print(diagnostic.kind, diagnostic.code, str(diagnostic))
```

`load_standard` fills system, user, project, local and environment slots using
the supplied context. `defaults` is below those slots and `flags` is above them.
`aliases` maps variable names to lists of key segments; `accepts` maps product
names to lists of accepted key paths. Environment prefixes apply in list order.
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
Panics inside the binding are caught and become `Internal`/`CFGPY.INTERNAL`.

Build a production wheel with `maturin build --release -m
crates/sc-config-py/Cargo.toml`. The stub and typing marker ship in the wheel.
CI also builds a separate wheel with `--features test-hooks` to test actual
panic containment and native diagnostic translation for variants the public
JSON-valued loader cannot produce. That wheel is for tests only and is never
uploaded as a production artifact. `tests/check_production.py` verifies those
hooks are absent from production wheels.
