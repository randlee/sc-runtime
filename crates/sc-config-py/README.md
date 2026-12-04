# sc-config for Python

Load JSON, YAML and TOML through the synchronous Rust `sc-config` engine.
Python 3.11 or newer is required; PyYAML is not required.

After the 0.4.0 release is published, install it with
`python -m pip install sc-config-py==0.4.0` and import it as `sc_config`.

```python
import sc_config

result = sc_config.load_standard(
    "sc", ["plan-anchor"], project_root=".", env_prefixes=["PLAN_ANCHOR_"]
)
if result["ok"] is True:
    config = result["value"]
    sources = result["provenance"]
else:
    error = result["error"]
    print(error["code"], error["message"], error["recovery"])
```

The only public functions are `load_standard` and `load_files`. Both return
plain dictionaries: success contains `ok=True`, `value` and `provenance`;
failure contains `ok=False` and `error`. Error dictionaries contain the core's
stable `code`, Display `message` and `recovery`. Callers should ignore future
unknown error keys. Provenance rows are JSON lists `[key_path, kind, name]`,
where `key_path` is a list of string segments.

| Error key | Meaning |
| --- | --- |
| `code` | Stable code identifying the failure. |
| `message` | Human-readable diagnostic. |
| `recovery` | Suggested next step. |

Common codes are `CFG.MISSING_DEFAULT` (required file absent), `CFG.READ`
(unreadable file), `CFG.PARSE` (invalid input), `CFG.AMBIGUOUS_FILE`
(competing files), `CFG.UNSUPPORTED_FORMAT`, `CFG.OVERRIDE`, `CFG.NON_UNICODE`,
`CFG.UNKNOWN_KEY`, and `APP.INVALID_NAME`. The core also defines
`CFG.DESERIALIZE` and `CFG.SOURCE`.

| Provenance kind | Name identifies |
| --- | --- |
| `file` | File path. |
| `env` | Environment variable. |
| `default` | Built-in default. |
| `flag` | Supplied flag value. |

`load_standard(family, products, *, project_root=None, home=None,
system_dir=None, environment=None, env_prefixes=None, aliases=None,
accepts=None, defaults=None, flags=None)` fills system, user, project, local
and environment slots using the supplied context. `defaults` is below those
slots and `flags` is above them. `aliases` maps variable names to key segment
lists; `accepts` maps product names to lists of accepted key paths. Environment
prefixes apply in list order. For each product, system and user folders probe
`<product>.<ext>` and `<product>.local.<ext>`; the project folder is
`<project_root>/.<family>/` with the same names. The system folder is the
supplied `system_dir`; the user folder is `home`, then `<FAMILY>_HOME`, then
`~/.<family>/`. Extensions are `json`, `yaml`, `yml`, and `toml`; multiple
files for one stem in one folder return `CFG.AMBIGUOUS_FILE`.
Applied environment and alias paths accept at
most 64 segments, using the core's limit.

`load_files(files, *, environment=None, env_prefixes=None, defaults=None)`
loads `(path, optional)` pairs in order. Paths accept strings and `os.PathLike`
objects. An absent required file returns `CFG.MISSING_DEFAULT`; an absent
optional file is skipped. `environment=None` snapshots Python's `os.environ`
at the call; an explicit dictionary supplies the entire environment.
On Unix, a non-Unicode value for a matching variable returns
`CFG.NON_UNICODE`; a non-matching variable is ignored.

Defaults and flags pass through Python's `json.dumps` and Rust's JSON parser;
results pass back through Python's `json.loads`. Wrong argument types and
non-JSON or cyclic input shapes raise `TypeError` or `ValueError` before
loading. Configuration failures return dictionaries. A Rust panic is a bug
and retains PyO3's panic behavior.

## Building and testing

With maturin 1.14.1 or newer installed, run from the repository root:

```sh
just test sc-config-py-wheel
```

The recipe builds one production wheel variant, installs it in a fresh
virtual environment, and runs the Python tests and strict Pyright example.
It also exports an sdist, rebuilds it outside the checkout, deletes its
extracted sources and runs the Python tests in another fresh environment.
Both wheels must carry the stub and `py.typed`, and both test environments
must fail to import PyYAML. CI runs the recipe on all six supported platforms;
only the production wheel and source archive are publication artifacts.

To build a production wheel alone:

```sh
maturin build --release -m crates/sc-config-py/Cargo.toml
```

The strict typing example is `examples/typed.py`; `pyrightconfig.json` selects
it with strict mode and Python 3.11. The wheel check runs Pyright against the
installed wheel. Map arguments are concrete `dict` objects; annotate their
inner `Sequence` values explicitly when preparing dictionaries separately.
