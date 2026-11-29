# `sc-config` Requirements

**ID Range:** REQ-CFG-0001 through REQ-CFG-0012; NFR-CFG-0001 through NFR-CFG-0003  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-28  
**Owner:** sc-runtime maintainers  

---

Crate-level requirements for `sc-config`. Repo-level requirements are in
[`../requirements.md`](../requirements.md); this crate's architecture and ADRs
are in [`architecture.md`](architecture.md). Extracted from
[`../sc-runtime-design.md`](../sc-runtime-design.md). Entries follow the
shared SC requirement and ADR templates: each entry has the sections
Requirement Statement, Rationale and Success Criteria, in that order. An id is
never reused. Only ids with **Status: Active** are binding. An id with
**Status: Proposed** is a design under review: it binds nothing, sprint plans
must not cite it as governing, and it becomes binding only when a later change
sets its status to Active.

## Purpose

`sc-config` gives any Rust program its configuration: JSON files with
environment-variable overrides, deserialised into the caller's own serde types.
It is useful on its own, outside any sc-runtime daemon. In a generated project
both the daemon and the CLI use it to load the same config files, which is how
they agree on the endpoint and the instance root.

## ID Ranges

| Range | Area | Status |
|---|---|---|
| REQ-CFG-0001 through REQ-CFG-0004 | Requirements | Active |
| REQ-CFG-0005 through REQ-CFG-0009 | Requirements: layered engine ([ADR-CFG-0004](architecture.md)) | Proposed |
| REQ-CFG-0010 | Requirements: standard layer order ([ADR-CFG-0005](architecture.md)) | Proposed |
| REQ-CFG-0011 through REQ-CFG-0012 | Requirements: YAML and TOML file formats (phase e) | Approved Phase E target |
| NFR-CFG-0001 through NFR-CFG-0003 | Non-functional requirements | Active |

---

## REQ-CFG-0001: `load` merges `default.json` and `local.json`

**Status:** Active  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** unchanged by the `yaml` and `toml` features: `load` and `Loader` read only `config/default.json` and `config/local.json`, as JSON ([REQ-CFG-0011](requirements.md) item 7).

**Proposed amendment:** [ADR-CFG-0004](architecture.md) and [REQ-CFG-0008](requirements.md) re-express this behaviour on the layered engine without changing it. Until they are Active this item stands as written.

### Requirement Statement

This item covers the file layer of the `sc-config` crate (`crates/sc-config`).
The design fixes the two file names and that `local.json` is gitignored. The
merge rules below are decided in this document.

The crate MUST export this function:

```rust
pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>
```

`app` is an `sc_config::AppName`. Callers construct it with `AppName::new` or
`TryFrom<&str>`. A name that is empty, longer than 64 bytes, or outside ASCII
letters, digits, `-`, and `_` fails in that constructor with
`ConfigError::InvalidName` and stable code `APP.INVALID_NAME`. It does not
reach `load`. The name still selects only the environment-variable prefix
(entry 9). Display is `as_str` or `AsRef<str>`. The type does not implement
`Deref`.

1. `load` MUST read `config/default.json`, resolved against the process's
   current working directory.
2. `config/default.json` MUST exist. If it does not, `load` MUST return the
   `ConfigError` variant for a missing default file
   ([REQ-CFG-0004](requirements.md)).
3. `load` MUST read `config/local.json` from the same directory when that file
   exists.
4. An absent `config/local.json` MUST NOT be an error. The result is then
   built from `config/default.json` alone.
5. Each file MUST be read as bytes and parsed as one JSON document into a
   `serde_json::Value` (`serde_json::from_slice`).
6. `load` MUST merge the `local.json` value over the `default.json` value with
   the function `merge(base, overlay)` defined in the table below.
7. `load` MUST then apply the environment-variable overrides of app `app` to
   the merged value. Those overrides take precedence over both files
   ([REQ-CFG-0002](requirements.md)).
8. `load` MUST deserialise the final value into `T` exactly once, with
   `serde_json::from_value::<T>`.
9. The `app` argument MUST NOT change which files are read. It selects only
   the environment-variable prefix.
10. `load` MUST NOT write, create or modify any file.

`merge(base, overlay)`, decided in this document:

| `base` is | `overlay` is | Result |
|---|---|---|
| JSON object | JSON object | An object holding every key of `base` and every key of `overlay`. A key present in both has the value `merge(base[key], overlay[key])`. |
| anything | string, number, boolean, array or `null` | `overlay`. Arrays are replaced whole; array elements are never merged or appended. `null` replaces the value; it does not delete the key. |
| string, number, boolean, array or `null` | JSON object | `overlay`. |

Precedence, lowest to highest: `config/default.json`, `config/local.json`,
environment variables.

Worked example. `config/default.json`:

```json
{
  "daemon": { "host": "127.0.0.1", "port": 7400 },
  "logging": { "level": "info", "targets": ["stdout", "file"] },
  "stores": { "sqlite": { "path": "data/app.db" } }
}
```

`config/local.json`:

```json
{
  "daemon": { "port": 9000 },
  "logging": { "level": null, "targets": ["stdout"] },
  "stores": "disabled"
}
```

Merged value, with no environment overrides set:

```json
{
  "daemon": { "host": "127.0.0.1", "port": 9000 },
  "logging": { "level": null, "targets": ["stdout"] },
  "stores": "disabled"
}
```

`daemon.host` survives because objects merge key by key. `logging.targets` is
replaced, not concatenated. `logging.level` becomes `null`. `stores` changes
from an object to a string because a non-object overlay replaces whatever is
beneath it.

### Rationale

`config/default.json` is checked in and documents every setting.
`config/local.json` is gitignored and holds one machine's differences.
Recursive object merge lets `local.json` change one nested key without
restating its siblings, so a developer's local file stays a few lines long.
Replacing arrays whole avoids the question of how two lists combine, which has
no answer that suits every setting. The design fixes the two file names and
says nothing about merge semantics; this item decides them so that every
project built on `sc-config` layers its files the same way.

### Success Criteria

All tests live in `crates/sc-config` and compare `serde_json::Value`s for
equality, so key order is irrelevant.

1. A unit test writes the `default.json` and `local.json` of the worked example
   into a temporary directory, loads with an empty environment into
   `serde_json::Value`, and asserts the result equals the merged value shown
   above.
2. A unit test with only `default.json` present asserts the load succeeds and
   the result equals the content of `default.json`.
3. A unit test with `default.json` `{"a":[1,2,3]}` and `local.json`
   `{"a":[9]}` asserts the result is `{"a":[9]}`.
4. A unit test with `default.json` `{"a":{"b":1,"c":2}}` and `local.json`
   `{"a":{"b":null}}` asserts the result is `{"a":{"b":null,"c":2}}`.
5. A unit test with `default.json` `{"a":1}` and `local.json` `{"a":{"b":2}}`
   asserts the result is `{"a":{"b":2}}`.
6. A unit test with `default.json` `{"a":1}`, `local.json` `{"a":2}` and an
   environment override that sets `a` to `3` asserts the result is `{"a":3}`.
7. A unit test with no `default.json` in the directory asserts the result is
   `Err` with the missing-default-file variant
   ([REQ-CFG-0004](requirements.md)).
8. A unit test lists the temporary config directory before and after a load
   and asserts the file names and file contents are unchanged.
9. A unit test loads one temporary config directory twice with an empty
   environment, once for app `my-app` and once for app `other-app`, and
   asserts the two results are equal: the app name does not change which
   files are read (entry 9).

---

## REQ-CFG-0002: Environment overrides named `APP__KEY__KEY`

**Status:** Active  

**Proposed amendment:** [ADR-CFG-0004](architecture.md) and [REQ-CFG-0008](requirements.md) re-express this behaviour on the layered engine without changing it. Until they are Active this item stands as written.

### Requirement Statement

This item covers the environment layer of the `sc-config` crate
(`crates/sc-config`). The design fixes only that JSON config files have
environment-variable overrides. The naming scheme, the value parsing and the
path rules below are decided in this document.

Overrides are applied to the `serde_json::Value` produced by merging
`config/default.json` and `config/local.json`
([REQ-CFG-0001](requirements.md)), before that value is deserialised into the
caller's type.

Variable name:

1. The prefix MUST be the app name with every ASCII lower-case letter
   upper-cased and every `-` replaced by `_`, followed by `__` (two
   underscores). App `my-app` gives prefix `MY_APP__`. `_` is already that
   character, so `my_app` yields the same prefix. `AppName::env_prefix` is
   the function that implements this rule.
2. A variable MUST be treated as an override if and only if its encoded name
   starts with that prefix. The comparison is exact and case-sensitive. Empty
   segments, application order, and non-Unicode names or values are decided
   below.
3. Every variable whose name does not start with the prefix MUST be ignored,
   whatever its value. `OTHER_APP__DAEMON__PORT` and `MY_APP_DAEMON_PORT`
   (single underscores) are both ignored for app `my-app`.
4. The part of the name after the prefix MUST be split at every
   non-overlapping occurrence of `__`, scanning left to right (Rust
   `str::split("__")`).
5. Each resulting segment MUST be converted to ASCII lower case. The segments,
   in order, are the key path. `MY_APP__DAEMON__MAX_CONNECTIONS` addresses key
   `max_connections` inside object `daemon`.
6. A single `_` MUST NOT separate segments. It is part of the key.
7. A key that contains an ASCII upper-case letter, or that contains `__`,
   cannot be addressed by an override. Array elements cannot be addressed; an
   array is overridden whole.

Value:

8. The variable's value MUST be parsed with
   `serde_json::from_str::<serde_json::Value>`.
9. If parsing succeeds, the parsed JSON value MUST be used. `8080` is a number,
   `true` is a boolean, `null` is JSON null, `["a"]` is an array, `{"x":1}` is
   an object and `"8080"` (with the quotes) is the string `8080`.
10. If parsing fails, the value MUST be used unchanged as a JSON string.
    `debug` becomes `"debug"`, `0.0.0.0` becomes `"0.0.0.0"` and the empty
    value becomes `""`.

Applying an override with key path `k1, k2, ..., kn`:

11. Starting at the document root, for each of `k1` to `k(n-1)`: if the current
    value is an object that lacks the key, an empty object MUST be created at
    that key. The walk then moves to the value at that key.
12. If the current value at any step of that walk, including the root, is not
    an object (it is a string, number, boolean, array or `null`), the load MUST
    fail with the `ConfigError` variant for an override that cannot be applied
    ([REQ-CFG-0004](requirements.md)). The document MUST NOT be silently
    restructured.
13. At the last object, key `kn` MUST be set to the override value. An existing
    value at `kn` is replaced whole, whatever its type. An override value that
    is an object replaces; it is not merged.
14. Overrides MUST take precedence over `config/default.json` and
    `config/local.json`.

**Decided:** An application name is `sc_config::AppName`, not a free `&str`.
`AppName::new` accepts only ASCII `A-Z`, `a-z`, `0-9`, `-`, and `_`, length 1
through 64 bytes. Every other string is `ConfigError::InvalidName` with code
`APP.INVALID_NAME`. The only accept and reject list is
`tests/fixtures/app-name-vectors.json`.

**Decided:** An empty path segment is the cannot-be-applied failure
(`ConfigError::Override`, code `CFG.OVERRIDE`). `MY_APP__`, `MY_APP__A____B`,
and `MY_APP__A__` each return that variant and carry the variable name. The
variable is not ignored.

**Decided:** Matching variables are applied in ascending order of the
variable name's encoded bytes. Process-environment order is not used. A name
that is a byte-prefix of another is applied first, so
`MY_APP__DAEMON__PORT` wins over `MY_APP__DAEMON` on the keys the longer path
sets.

**Decided:** A variable whose encoded name starts with the prefix, and whose
name or value is not valid Unicode, returns `ConfigError::NonUnicode` (code
`CFG.NON_UNICODE`) and carries the name as `OsString`. A non-Unicode name
that does not start with the prefix is ignored. The load does not panic and
does not apply a lossy conversion
([NFR-CFG-0001](requirements.md)).

Worked example for app `my-app`. Value after merging the files:

```json
{
  "daemon": { "host": "127.0.0.1", "port": 9000 },
  "logging": { "level": "info", "targets": ["stdout", "file"] }
}
```

Environment:

```text
MY_APP__DAEMON__PORT=8080
MY_APP__DAEMON__HOST=0.0.0.0
MY_APP__DAEMON__TLS=true
MY_APP__DAEMON__MAX_CONNECTIONS=5
MY_APP__LOGGING__LEVEL=debug
MY_APP__LOGGING__TARGETS=["stderr"]
MY_APP__STORES__SQLITE__PATH=data/other.db
MY_APP__LABEL="8080"
OTHER_APP__DAEMON__PORT=1
MY_APP_DAEMON_PORT=2
PATH=/usr/bin
```

Result:

```json
{
  "daemon": {
    "host": "0.0.0.0",
    "port": 8080,
    "tls": true,
    "max_connections": 5
  },
  "logging": { "level": "debug", "targets": ["stderr"] },
  "stores": { "sqlite": { "path": "data/other.db" } },
  "label": "8080"
}
```

`port` is the number `8080` and `label` is the string `"8080"`. `stores` and
`stores.sqlite` did not exist and were created. The last three variables do
not start with `MY_APP__` and are ignored. Adding `MY_APP__DAEMON__PORT__X=1`
to this environment makes the load fail, because `daemon.port` is a number and
cannot be descended into.

### Rationale

Deployments and CI need to change a setting without editing a file, and the
design requires environment-variable overrides for that reason. `__` is the
separator so that a key may itself contain `_`, which snake-case keys do.
Lower-casing the segments lets variables follow the upper-case convention
while JSON keys stay snake case. Parsing the value as JSON lets a number or a
boolean be overridden with the right type, so the caller's `u16` port field
still deserialises; falling back to a string keeps plain values such as paths
and log levels free of quoting. Failing on a path that runs through a
non-object value surfaces a typo or a stale variable instead of reshaping the
document behind the user's back. The design does not state a naming scheme;
this item decides one so that every `sc-config` application is overridden the
same way.

### Success Criteria

All tests live in `crates/sc-config`, use an in-memory environment and a
temporary config directory ([REQ-CFG-0003](requirements.md)), and do not set
process environment variables.

1. A unit test loads the merged value and the environment of the worked
   example into `serde_json::Value` for app `my-app` and asserts the result
   equals the result shown above.
2. A unit test asserts, one case each, that the values `8080`, `true`, `null`,
   `["a"]` and `{"x":1}` produce a JSON number, boolean, null, array and
   object at the addressed key.
3. A unit test asserts that the values `debug`, `0.0.0.0` and the empty value
   produce the JSON strings `"debug"`, `"0.0.0.0"` and `""`, and that the
   value `"8080"` (with quotes) produces the JSON string `"8080"`.
4. A unit test with file value `{"daemon":{"port":1}}` and only
   `OTHER_APP__DAEMON__PORT=2`, `MY_APP_DAEMON_PORT=3` and
   `my_app__daemon__port=4` set asserts that the result for app `my-app` is
   `{"daemon":{"port":1}}`.
5. A unit test with file value `{}` and `MY_APP__A__B__C=1` asserts the result
   is `{"a":{"b":{"c":1}}}`.
6. A unit test with file value `{"daemon":{"port":7400}}` and
   `MY_APP__DAEMON__PORT__X=1` asserts the result is `Err` with the
   cannot-be-applied variant and that the error names the variable
   `MY_APP__DAEMON__PORT__X`.
7. A unit test with file value `{"daemon":{"host":"h","port":1}}` and
   `MY_APP__DAEMON={"port":2}` asserts the result is `{"daemon":{"port":2}}`
   (replaced, not merged).
8. A unit test for app `my-app` deserialises into a struct with a field
   `port: u16` inside `daemon`, with `MY_APP__DAEMON__PORT=8080` set, and
   asserts `port == 8080`.

---

## REQ-CFG-0003: `Loader` takes explicit config directory and environment

**Status:** Active  

### Requirement Statement

This item covers the `Loader` type of the `sc-config` crate
(`crates/sc-config`).

1. The crate MUST export a public type `Loader`.
2. A `Loader` MUST be given three inputs explicitly by the caller: the app
   name, the config directory (a filesystem path), and the environment source.
3. The environment source MUST be an iterator of (variable name, value) pairs
   supplied by the caller. It may be built in memory, for example from a
   `Vec` of pairs.
4. `Loader` MUST expose `Loader::load::<T>()` for any
   `T: serde::de::DeserializeOwned`, returning `Result<T, ConfigError>`.
5. `Loader::load` MUST read `default.json` and `local.json` from the given
   config directory and from nowhere else.
6. `Loader::load` MUST take overrides from the given environment source and
   from nowhere else. It MUST NOT read the process environment.
7. `Loader::load` MUST apply the same file merge
   ([REQ-CFG-0001](requirements.md)) and the same override rules
   ([REQ-CFG-0002](requirements.md)) as the free function `load`.
8. The free function `load::<T>(app)` MUST be the convenience form. It MUST
   behave exactly as a `Loader` given app name `app`, the directory `config`
   resolved against the current working directory, and the process
   environment.
9. When reading the process environment, `load` MUST use
   `std::env::vars_os`. It MUST NOT use `std::env::vars`, which panics when
   any variable is not valid Unicode.
10. No code in the crate may call `std::env::set_var`,
    `std::env::remove_var` or `std::env::set_current_dir`, in `src/` or in
    tests. Setting the environment or the working directory of a child
    process with `std::process::Command::env` and
    `std::process::Command::current_dir` is allowed, because it does not
    change the state of the test process.
11. No file under `crates/sc-config`, code or tests, may contain a literal
    temporary-directory path or a literal home-directory path (`/tmp/`,
    `/home/`, `/Users/`). Tests MUST obtain their directories from a
    temporary-directory API. The repository-wide rule is
    [NFR-RUN-0005](../requirements.md): non-test code contains no such
    literal, and every test that writes files uses its own temporary
    directory. Extending the literal-path ban to this crate's test code is
    decided in this document.

Using `./config` and the process environment as the defaults of `load` is
decided in this document; the design fixes only the file names
`config/default.json` and `config/local.json`. The call takes
`AppName::new("my-app")`.

**Decided:** `Loader::new(app: AppName, config_dir: PathBuf, environment: Vec<(OsString, OsString)>) -> Loader`.
The constructor stores those arguments and does not return `Result`.
`Loader::load` and `load` return `Result<T, ConfigError>`. Environment pairs
are `OsString` so a non-Unicode value is reported instead of panicking.

### Rationale

The process environment and the current working directory are global to the
process. A test that sets a variable or changes directory races with every
other test in the same binary, and Rust's test runner runs tests in parallel
by default. The repository requires every test that touches the filesystem to
use its own temporary directory and to pass when run in parallel
([NFR-RUN-0005](../requirements.md)). Passing the directory and the
environment in explicitly makes that possible for this crate's own tests and
for the tests of any program that uses it.

### Success Criteria

1. Inspection: `crates/sc-config/src/lib.rs` exports `AppName`, `Loader`,
   `load` and `ConfigError`.
2. A unit test creates two temporary directories with different
   `default.json` content, builds one `Loader` per directory, and asserts each
   returns its own directory's values.
3. A unit test passes an in-memory environment containing `MY_APP__A=1` to a
   `Loader` for app `my-app` over file value `{"a":0}`, without setting any
   process variable, and asserts the result is `{"a":1}`.
4. A unit test passes an empty in-memory environment and asserts the result
   equals the file value.
5. An integration test covers the free function `load` (entries 8 and 9). It
   writes `config/default.json` with content `{"a":0}` under a temporary
   directory `D`. It starts a helper executable with `std::process::Command`,
   with `.current_dir(D)` and `.env("MY_APP__A", "1")`. The helper calls
   `sc_config::load::<serde_json::Value>` for `AppName::new("my-app")` and prints the result as
   JSON on standard output. The test asserts the printed value is `{"a":1}`.
   How the helper executable is built (for example a test-only binary target
   of the crate) is left to the implementation.
6. An integration test covers entry 6. It starts a helper executable the same
   way, with `.env("MY_APP__A", "1")` set on the child. The helper builds a
   `Loader` for app `my-app` over a directory whose `default.json` is
   `{"a":0}`, with an empty in-memory environment, and prints the result. The
   test asserts the printed value is `{"a":0}`: a matching variable in the
   process environment is not read.
7. `cargo test -p sc-config` passes with the default parallel test runner,
   and passes when two such commands run at the same time.
8. `grep -rnE "set_var|remove_var|set_current_dir" crates/sc-config` returns
   no match.
9. `grep -rn "env::vars()" crates/sc-config/src` returns no match.
10. `grep -rnE "/tmp/|/home/|/Users/" crates/sc-config` returns no match: no
    fixed temporary or home path in code or tests (entry 11).

---

## REQ-CFG-0004: `ConfigError` variants name the file or variable at fault

**Status:** Active  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** failure 3 covers any format a `FileSource` parses ([REQ-CFG-0011](requirements.md)): `Parse { path, line, column, message }` keeps its fields, with line and column from the parser of that format. Two new failures are in [REQ-CFG-0009](requirements.md).

**Proposed amendment:** [REQ-CFG-0009](requirements.md) adds variants and makes `ConfigError` `#[non_exhaustive]`; existing variants are unchanged, except that `MissingDefault` is returned for any absent required file, not only `default.json`. Until it is Active this item stands as written.

### Requirement Statement

This item covers the public error enum `ConfigError` of the `sc-config` crate
(`crates/sc-config`). It is the error type of `load` and of `Loader::load`.

`ConfigError` MUST have one distinct variant for each failure in this table.
Each variant MUST carry the listed data as typed fields, not only inside a
message string.

| # | Failure | Data the variant MUST carry |
|---|---|---|
| 1 | `default.json` does not exist in the config directory | the full path that was looked for |
| 2 | `default.json` or `local.json` exists but cannot be read (for example permission denied, or the path is a directory) | the file path |
| 3 | a file's content is not valid JSON; this includes content that is not valid UTF-8, because JSON text is UTF-8 | the file path, and the line and column reported by `serde_json::Error::line()` and `column()` |
| 4 | an environment override cannot be applied because its key path passes through a value that is not a JSON object | the full environment variable name |
| 5 | the merged document does not deserialise into the caller's type `T` | the message of the `serde_json::Error`, the paths of the files that were read, and the names of the environment variables that were applied |

1. A missing `local.json` MUST NOT produce an error.
2. A `local.json` that exists but cannot be read MUST produce failure 2, not
   be skipped.
3. Failure 1 and failure 2 MUST be distinct variants: "file not found" for
   `default.json` is failure 1, every other I/O error is failure 2.
   The failure 2 variant SHOULD also carry the underlying `std::io::Error` or
   its `std::io::ErrorKind`.
4. `ConfigError` MUST implement `std::fmt::Debug`, `std::fmt::Display` and
   `std::error::Error`.
5. The `Display` text of every variant MUST contain the file path or the
   variable name that the variant carries.
6. The `Display` text of failure 3 MUST contain the line and the column.
7. Failure 5 lists contributing files and variables because the type mismatch
   is found in the merged document, where the origin of a value is no longer
   known.

**Decided:** The five load failures are `MissingDefault { path }`,
`Read { path, source }` where `source` is `std::io::Error`,
`Parse { path, line, column, message }`, `Override { variable }`, and
`Deserialize { message, files, variables }`. Name construction adds
`InvalidName { name }` with code `APP.INVALID_NAME`. A prefix-matching
non-Unicode environment entry adds `NonUnicode { variable }`. Stable codes
and recovery steps are the error inventory in
[ADR-CFG-0001](architecture.md).

### Rationale

A configuration error is the first failure a new user meets, and in a
generated project `main.rs` prints this error to the terminal and exits before
any logging exists. "Invalid config" with no file or key leaves the user
searching two files and the environment. Naming the file, the position or the
variable turns the message into a fix. Distinct variants with typed fields let
a calling program branch on the failure, for example to print a hint that
`config/default.json` must be run from the project root, without parsing
message text.

### Success Criteria

All tests live in `crates/sc-config` and use a `Loader` with a temporary
directory and an in-memory environment.

1. A test with an empty config directory asserts `Err` with the failure 1
   variant and that the carried path ends with `default.json`.
2. A test in which `default.json` is a directory (not a file) asserts `Err`
   with the failure 2 variant carrying that path.
3. A test in which `local.json` is a directory asserts `Err` with the failure
   2 variant carrying the `local.json` path.
4. A test with `default.json` content `{"a": 1,\n  "b": }` asserts `Err` with
   the failure 3 variant, the `default.json` path, and line `2`.
5. A test with a valid `default.json` and `local.json` content `{` asserts
   `Err` with the failure 3 variant carrying the `local.json` path. A second
   case with `default.json` containing the bytes `FF FE 00` asserts the
   failure 3 variant carrying the `default.json` path.
6. A test with file value `{"a":1}` and variable `MY_APP__A__B=2` for app
   `my-app` asserts `Err` with the failure 4 variant carrying the name
   `MY_APP__A__B`.
7. A test with file value `{"port":"not-a-number"}`, a `local.json` of `{}`,
   variable `MY_APP__NAME=x`, and target struct `{ port: u16, name: String }`
   asserts `Err` with the failure 5 variant, that the carried file list
   contains both file paths, and that the carried variable list contains
   `MY_APP__NAME`.
8. For each of the five errors produced above, a test asserts that
   `to_string()` contains the carried file path or variable name, and for
   failure 3 the line number.
9. A compile-time test asserts `ConfigError: std::error::Error`, for example
   `fn assert_error<E: std::error::Error>() {}` called with `ConfigError`.

---

## REQ-CFG-0005: One layered engine over caller-supplied sources

**Status:** Proposed  

### Requirement Statement

This item covers the layered engine of `sc-config` (`crates/sc-config`):
`Layers`, the `LayerSource` trait and `Layer`. `Loader`
([REQ-CFG-0008](requirements.md)) and `StandardLayers`
([REQ-CFG-0010](requirements.md)) are stacks built on it; the crate has no
other load pipeline ([ADR-CFG-0004](architecture.md)).

1. `LayerSource` MUST be a public, object-safe, unsealed trait:

   ```rust
   pub trait LayerSource {
       fn load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>;
   }
   ```

   `base` is the value accumulated from the layers below, read-only.
   `Ok(None)` means the source is absent and contributes nothing.
2. `Layer::new(source: Source, value)` builds a layer; `source` is what
   provenance reports for all its leaves ([REQ-CFG-0007](requirements.md)).
   `EnvSource` attributes each leaf to its own variable internally; the
   variables applied and the files read come from those sources.
   A key path is a list of string segments; criteria write it as
   `["a","b"]`.
3. `Layers::new()` creates an empty stack and `Layers::push(source)` adds a
   source as the new highest layer. Precedence is push order.
4. `Layers::resolve()` MUST call each source's `load` once, lowest first,
   with the value accumulated so far; skip `Ok(None)`; return the first
   `Err` unchanged; and fold each layer onto the accumulated value with
   `merge` from [REQ-CFG-0001](requirements.md). It starts from `{}` and
   returns a `Resolved`. On a deserialise failure, `Deserialize.files` and
   `Deserialize.variables` list the files and variables that contributed
   (REQ-CFG-0004 criterion 7).
5. `Layers::load::<T>()` MUST equal `resolve()` followed by
   `Resolved::deserialize::<T>()`, which calls `serde_json::from_value::<T>`
   once on the final value. No layer is deserialised into `T` on its own
   ([ADR-CFG-0002](architecture.md) item 4).

### Rationale

PR #153 added a second loader with its own file checks, environment order
and a fixed precedence. One engine over caller-supplied sources removes the
fork, and the public trait is the extension point: a consumer that needs a
keychain, a remote store or another file format writes a source.

### Success Criteria

Tests live in `crates/sc-config/tests` and use `ValueSource`
([REQ-CFG-0006](requirements.md)) unless stated.

1. Stack `[{"a":1,"b":1}, {"a":2}]` resolves to `{"a":2,"b":1}`; pushed in
   reverse it resolves to `{"a":1,"b":1}`.
2. A source defined in the test file implements `LayerSource` and its value
   appears in the result.
3. A source returning `Ok(None)` leaves the result unchanged.
4. A source returning `Err` makes `load` return that error, and a source
   above it is never called (it holds a per-test `Arc<AtomicUsize>`).
5. An empty stack loads a `#[serde(default)]` struct as its default.
6. A `T` whose `Deserialize` increments a per-test `Arc<AtomicUsize>` is
   deserialised once for a three-layer stack.
7. A load over an existing `default.json` and an empty `local.json` that
   fails to deserialise lists both files in `Deserialize.files`.

---

## REQ-CFG-0006: Built-in file, environment and value sources

**Status:** Proposed  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** item 1 becomes: "`FileSource::new(path)` reads one file and parses it by its extension, as [REQ-CFG-0011](requirements.md) states; a `.json` file keeps the parsing and error rules of REQ-CFG-0001 and REQ-CFG-0004. A path that exists but is not a regular file is `ConfigError::Read`." The Rationale sentence "Other formats and other naming schemes are a consumer's own `LayerSource`, not options here" becomes "YAML and TOML are built-in behind the `yaml` and `toml` features (REQ-CFG-0011); other formats and naming schemes are a consumer's own `LayerSource`."

### Requirement Statement

This item covers the three sources `sc-config` ships. Each implements
`LayerSource` ([REQ-CFG-0005](requirements.md)).

**`FileSource`**

1. `FileSource::new(path)` reads one JSON file with the parsing and error
   rules of [REQ-CFG-0001](requirements.md) and
   [REQ-CFG-0004](requirements.md). A path that exists but is not a regular
   file is `ConfigError::Read`.
2. A file is required by default: absent is `ConfigError::MissingDefault
   { path }`. `.optional()` makes an absent file return `Ok(None)`.
3. `.accepts(paths)` limits the file to the given key paths: a leaf outside
   them is `ConfigError::UnknownKey { path, key }`; a leaf is inside an
   accepted path when its path equals it or lies under it. Without
   `.accepts`, every key is allowed.

**`EnvSource`**

4. `EnvSource::new(prefix: impl Into<String>, environment)` takes the
   prefix exactly as the consumer gives it (for example `DECIDR_` or
   `MY_APP__`) and matches it literally against each variable name in the
   explicit `Vec<(OsString, OsString)>`. The rest of the name is turned
   into a key path and the value parsed exactly as in
   [REQ-CFG-0002](requirements.md) items 4 onward: same splitting on `__`,
   same JSON or string parsing, same order and the same errors. It never
   reads the process environment. An empty prefix matches every variable.
   `Loader` passes `app.env_prefix()`, so its behaviour is unchanged.
5. `.alias(variable, path)` maps one exact variable name to a key path,
   with the same value parsing. Aliases are applied after prefixed
   variables, in ascending byte order of the variable name.
6. An override through a non-object in `base` fails with `CFG.OVERRIDE`,
   as in REQ-CFG-0002; each overridden path is replaced whole and reported
   in provenance under its variable.

**`ValueSource`**

7. `ValueSource::new(source, value)` contributes a caller-built
   `serde_json::Value`, for defaults and parsed command-line flags.
   `sc-config` does not parse command lines.

### Rationale

These are the sources the template and sc-agent use. An environment value
and a file value for the same setting reach `T` the same way, through the
one merged value. Other formats and other naming schemes are a consumer's
own `LayerSource`, not options here. `accepts` is sc-agent's per-file key
set (REQ-SAG-0019).

### Success Criteria

1. An absent file returns `MissingDefault`; with `.optional()` it returns
   `Ok(None)`. A directory at the path returns `Read`.
2. `.accepts([["a"]])` over `{"a":1,"b":2}` returns `UnknownKey` naming
   `b`; `.accepts([["laya"]])` over `{"laya":{"port":1}}` loads.
3. The REQ-CFG-0002 success criteria pass against
   `EnvSource::new("MY_APP__", env)`, and with prefix `DECIDR_` the
   variable `DECIDR_LAYA__PORT=1` sets `{"laya":{"port":1}}`.
4. `.alias("SC_PROJECT", ["project"])` with `SC_PROJECT=x` sets
   `{"project":"x"}`.
5. `MY_APP__A__B=2` over a base `{"a":1}` returns `Override`.

---

## REQ-CFG-0007: Per-leaf provenance

**Status:** Proposed  

### Requirement Statement

This item covers the provenance in `Resolved`
([REQ-CFG-0005](requirements.md)).

1. `Source { kind, name }` and `SourceKind { File, Env, Flag, Default,
   Custom(String) }` MUST be public, `#[non_exhaustive]`, `Clone`, `Eq`,
   `Display` and `Serialize`, built with `Source::file`, `env`, `flag`,
   `default` and `custom`. A consumer's own kind uses `Custom`.
2. A leaf is a scalar, an array, `null` or an empty object of the merged
   value.
3. `Resolved::rows()` returns every leaf as
   `ResolvedRow { path, source, value }` (`Serialize`,
   `#[non_exhaustive]`), sorted by path:
   `path` is the leaf's segments, `source` the source of the highest layer
   that set it (an environment leaf names its variable) and `value` the
   JSON value. A leaf replaced by a higher layer has no row.

### Rationale

sc-agent's `config show` needs to say where each setting came from.

### Success Criteria

1. Stack `[file {"a":{"b":1,"c":2}}, env MY_APP__A__B=3]` gives rows
   `a.b` from `MY_APP__A__B` with `3` and `a.c` from the file with `2`.
2. Stack `[{"a":{"b":1}}, {"a":5}]` gives a row for `a` and none for `a.b`.
3. A source with `Source::custom("keychain", "login")` is reported as such.
4. `serde_json::to_value(rows)` succeeds.

---

## REQ-CFG-0008: `Loader` runs on the layered engine, unchanged

**Status:** Proposed  

### Requirement Statement

`Loader::load` MUST run on `Layers` ([REQ-CFG-0005](requirements.md)), and
every behaviour of [REQ-CFG-0001](requirements.md) through
[REQ-CFG-0004](requirements.md) is unchanged.

### Rationale

Running `Loader` on the engine leaves one pipeline.

### Success Criteria

1. Every existing test in `crates/sc-config/tests` passes without edits.

---

## REQ-CFG-0009: New `ConfigError` variants

**Status:** Proposed  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** item 2's table gains two rows, each with a stable code and recovery step in the [ADR-CFG-0001](architecture.md) inventory: `AmbiguousFile { paths }` with code `CFG.AMBIGUOUS_FILE` ([REQ-CFG-0011](requirements.md) item 5), and `UnsupportedFormat { path, extension, feature }` with code `CFG.UNSUPPORTED_FORMAT` (REQ-CFG-0011 items 3 and 4). `ConfigError` is already `#[non_exhaustive]`, so the additions are not breaking.

### Requirement Statement

1. `ConfigError` stays the crate's only error type and becomes
   `#[non_exhaustive]`.
2. It gains these variants, each with a stable code and a recovery step in
   the [ADR-CFG-0001](architecture.md) inventory and a `Display` that names
   the path, key or source it carries:

   | Variant | Code |
   |---|---|
   | `UnknownKey { path, key }` | `CFG.UNKNOWN_KEY` |
   | `SourceFailed { origin: Source, message }` | `CFG.SOURCE` |

   A consumer's `LayerSource` reports its own failure as `SourceFailed`.
3. Existing variants and their fields are unchanged; `MissingDefault`
   now means any absent required file.

### Rationale

One error type keeps the actionable-error contract of REQ-CFG-0004 for the
new paths. `#[non_exhaustive]` lets the next variant land without breaking
callers.

### Success Criteria

1. Each new variant is triggered by a test that asserts its `code()` and
   that its `Display` names the carried path, key or source.
2. A test outside the crate matches `ConfigError` with a wildcard arm.

---

## REQ-CFG-0010: `StandardLayers` enforces one layer order

**Status:** Proposed  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** item 7 reads `<product>.<ext>` and `<product>.local.<ext>` in place of `<product>.json` and `<product>.local.json`, where `<ext>` is chosen per stem by [REQ-CFG-0011](requirements.md) item 5. `<product>` and `<product>.local` are different stems, so `settings.yaml` beside `settings.local.json` is allowed. Folders (item 6) are unchanged: a tool's file is `<project_root>/.<family>/<tool>.<ext>`, for example `.sc/plan-anchor.yaml` with family `sc` and product `plan-anchor` (owner ruling 2026-11-28: consumers move their files; there is no per-tool sub-folder).

### Requirement Statement

This item covers `StandardLayers`, the stack products use
([ADR-CFG-0005](architecture.md)).

1. The standard slots, lowest first, are the variants of the public enum
   `Slot` (`#[non_exhaustive]`): `Defaults`, `System`, `User`,
   `Project`, `Local`, `Env`, `Flags`.
2. `StandardLayers::new(ctx: StandardContext)` and one method per slot,
   each taking `self` and returning `Self`: `.defaults(value)`,
   `.system()`, `.user()`, `.project()`, `.local()`, `.env(prefixes)`,
   `.flags(value)`. `prefixes` is the consumer's list of literal env
   prefixes, one per product (REQ-CFG-0006 item 4), applied in list order
   so a later prefix wins; aliases apply after all of them. A slot not
   called is not loaded; calling one again replaces the earlier call.
   Call order does not matter: slots load in slot order.
3. `.load::<T>()` and `.resolve()` build the stack and return what
   `Layers` does (REQ-CFG-0005).
4. `.insert(above: Slot, source: impl LayerSource + 'static)` adds a
   consumer source directly above the named slot; several at one point
   apply in call order. There is no way to reorder slots.
5. `StandardContext::new(family: AppName, products: Vec<AppName>,
   environment: Vec<(OsString, OsString)>)` names the folder and the files. `.with_home(dir)`,
   `.with_system_dir(dir)` and `.with_project_root(dir)` set the folders.
   `.with_home_var(name: impl Into<String>)` sets, verbatim, the name of the
   variable that relocates the user folder; the default is
   `family.env_prefix()` with its trailing `__` replaced by `_HOME`
   (`sc-agent` gives `SC_AGENT_HOME`). The home variable is never applied
   as an environment override, whatever the env prefixes.
6. Folders: System is the system dir. User is, first match wins:
   `with_home(dir)` if set; else the home variable (item 5) if set and
   non-empty in the context's environment. Either is used as the user
   folder itself, with nothing appended. Otherwise
   `<home>/.<family>/`, where `<home>` is `USERPROFILE` on Windows and
   `HOME` elsewhere, from the context's environment. Project and Local are
   `<project_root>/.<family>/`. A slot whose folder is not set reads
   nothing.
7. Files: in every folder, each product's `<product>.json` is read in list
   order, then each product's `<product>.local.json` in list order, so a
   local file wins. In the project folder the `.json` files are the
   `Project` slot and the `.local.json` files are the `Local` slot; in the
   system and user folders both belong to that folder's slot. Every file is
   an optional `FileSource`.
8. `.accepts(product, paths)` applies `FileSource::accepts` to that
   product's files in every slot; a product not in the context is ignored.
9. `.alias(variable, path)` adds an alias to the `Env` slot; calling it
   fills that slot even when `.env` is not called.

### Rationale

If each product picks its own order and paths, products built on
`sc-config` behave differently. One builder with fixed slots and
consumer-given names (family, products, env prefix, aliases) makes them
behave the same and keeps the folder layout `~/.<family>/<product>.json`
that sc-agent uses.

### Success Criteria

Tests use temporary directories passed with `with_home`,
`with_system_dir` and `with_project_root`.

1. A value set in every slot resolves to the `Flags` value; with `Flags`
   removed, to `Env`; and so on down to `Defaults`. Calling the slot
   methods in reverse order gives the same result.
2. `.flags(a)` then `.flags(b)` resolves to `b`.
3. A source inserted above `Slot::User` overrides the user file and is
   overridden by the project file.
4. With family `sc-agent` and products `[sc-agent, decidr]`,
   `decidr.json` overrides `sc-agent.json` in the same folder, and
   `decidr.local.json` in the project folder overrides both.
5. An unset system dir, home or project root reads nothing for that slot.
6. `.accepts("decidr", [["model"]])` with `decidr.json` holding `log_root`
   returns `UnknownKey`.
7. `.env(["A_", "B_"])` with `A_X=1` and `B_X=2` gives `x` = `2`.
8. With no `with_home` and `HOME` (or `USERPROFILE` on Windows) set to a
   temporary directory in the context's environment, `.user()` reads
   `<home>/.<family>/`. With `SC_AGENT_HOME` also set to another temporary
   directory, `.user()` reads that directory instead, and with
   `.with_home_var("ATM_HOME")` it reads the directory named by
   `ATM_HOME`. With `with_home(dir)` also set, it reads `dir`. With prefix
   `SC_AGENT_` and `SC_AGENT_HOME` set, the result has no `home` key.
9. `.alias("SC_PROJECT", ["project"])` with no `.env` call and
   `SC_PROJECT=p` gives `project` = `"p"`. With `.env(["SC_AGENT_"])` also called and
   `SC_AGENT_PROJECT=q`, `project` is still `"p"`: aliases apply after the
   prefixes, whatever the call order.

---

## REQ-CFG-0011: `FileSource` picks the parser by extension

**Status:** Approved Phase E target, 2026-11-28; implementation planned in e-1  

### Requirement Statement

This item covers how `FileSource` ([REQ-CFG-0006](requirements.md)) and
`StandardLayers` ([REQ-CFG-0010](requirements.md)) handle file formats.

1. The extension of the path, compared ASCII case-insensitively, picks the
   parser: `.json` uses `serde_json`; `.yaml` and `.yml` use `serde-saphyr`
   when the `yaml` feature is enabled; `.toml` uses `toml` when the `toml`
   feature is enabled.
2. Every parser produces one `serde_json::Value`. Merge, `accepts`,
   provenance and deserialisation never see the format
   ([ADR-CFG-0002](architecture.md)).
3. A `.yaml`, `.yml` or `.toml` path whose feature is not enabled returns
   `ConfigError::UnsupportedFormat { path, extension, feature }`, naming
   the feature to enable. This check comes before the absent-file check,
   so `.optional()` does not hide it.
4. A path with any other extension, or with none, is read as JSON, as
   today (REQ-CFG-0006 item 1). This release breaks no existing caller:
   the only consumer outside this crate, sc-agent
   (`crates/sc-agent/src/lib.rs`), passes `sc-agent.json`, `decidr.json`
   and `decidr.local.json` (checked 2026-11-28 with
   `grep -rn "FileSource::new"` over sc-runtime and sc-agent).
5. `StandardLayers` looks for each stem (`<product>` and
   `<product>.local`, REQ-CFG-0010 item 7) with every extension that is
   enabled: `.json` always, `.yaml` and `.yml` with `yaml`, `.toml` with
   `toml`. When none exists, the slot reads nothing for that stem. When one
   exists, it is read. When two or more exist in one folder,
   `ConfigError::AmbiguousFile { paths }` lists every path found, in
   byte order. A file whose extension is not enabled is not looked for,
   so a default build behaves exactly as before.
6. A UTF-8 byte-order mark at the start of a YAML or TOML file is
   accepted; other non-UTF-8 content is `Parse`, as for JSON.
7. `load` and `Loader` stay JSON-only: they read `config/default.json` and
   `config/local.json` ([REQ-CFG-0001](requirements.md)) whatever features
   are enabled.
8. One internal table, with one row per extension (extension, feature,
   parser function returning `serde_json::Value`), is the only place a
   format is named. `FileSource` dispatch, the probe list of item 5 and the
   `UnsupportedFormat` text all read it, so adding a format is a one-row
   change. The table is not public.
9. `ConfigError::AmbiguousFile` and `ConfigError::UnsupportedFormat` exist
   in every build, whatever features are enabled.

### Rationale

Owner request (GitHub #165, verbatim): "expose yml parsing and create
sc-config wheel that supports .sc/ config yml parsing in addition to yml
parsing options for consuming sc-runtime apps". GitHub #152 asks for TOML
for hand-edited files that need comments. Parsing to `serde_json::Value`
keeps one merge and one deserialise for all formats. Refusing two files
for one stem avoids a silent precedence rule between formats.

### Success Criteria

Tests run with `--all-features` unless stated.

1. One document written as JSON, YAML and TOML, with no null value (TOML
   has none), resolves to equal values and equal provenance rows apart
   from the path.
2. `x.json` and `x.yaml` in one project folder return `AmbiguousFile` with
   both paths; so do `x.yaml` and `x.yml`. `x.yaml` with `x.local.json`
   loads, the local file winning.
3. Built without `yaml`, `FileSource::new("a.yaml").optional()` returns
   `UnsupportedFormat` naming `yaml`, whether or not the file exists.
4. `FileSource::new("a.conf")` and `FileSource::new("a")` holding
   `{"x":1}` load `x` = `1` as JSON in every build.
5. Default-feature build: a project folder holding `p.json` and `p.yaml`
   loads `p.json` and ignores `p.yaml`.
6. `Loader` with `config/default.yaml` and no `default.json` returns
   `MissingDefault`.

---

## REQ-CFG-0012: YAML and TOML input limits and typed errors

**Status:** Approved Phase E target, 2026-11-28; implementation planned in e-1  

### Requirement Statement

This item covers the content rules for YAML and TOML files. Each failure
below is `ConfigError::Parse` with the file path, the line and column the
parser reports (1-based; `0` when the parser gives none), and a message
naming the rule.

1. YAML is read with the YAML 1.2 core schema. `yes`, `no`, `on`, `off`
   and their capitalised forms are strings; `0123` is the integer `123`;
   `~` and `null` are null; a timestamp-looking scalar is a string.
2. A YAML file holds exactly one document. An empty file, or a second
   document, is `Parse`.
3. YAML aliases are allowed with these limits, set through
   `serde_saphyr::Budget`: at most 64 alias uses per file. Exceeding it is
   `Parse`.
4. YAML merge keys (`<<`) are `Parse`. Tags other than the core-schema
   tags are `Parse`.
5. A mapping key that is not a string is `Parse`, in YAML. TOML keys are
   always strings.
6. A duplicate key in one mapping or table is `Parse` in YAML and in
   TOML. JSON is unchanged: `serde_json` keeps the last value
   (criterion 6).
7. A value `serde_json::Value` cannot hold is `Parse`: YAML or TOML
   `inf`, `-inf` and `nan`; an integer outside `i64` and `u64`.
8. A TOML date, time or date-time becomes its RFC 3339 string.
9. Nesting depth is at most 64 in YAML (counted after alias expansion) and
   in TOML; deeper is `Parse`. JSON is unchanged: `serde_json`'s own
   recursion limit of 128 applies, as today.

### Rationale

YAML 1.1 typing silently turns `NO` into `false`. Aliases can expand a
small file into a very large value, so expansion is capped. Rejecting
values that `serde_json::Value` cannot hold keeps the one merged value
exact. The limits are fixed numbers so tests and consumers can rely on
them; no consumer has asked to change them.

### Success Criteria

1. `country: NO`, `flag: yes`, `id: 0123` and `when: 2001-12-14` load as
   `"NO"`, `"yes"`, `123` and `"2001-12-14"`.
2. A file with `---` separating two documents, and an empty file, return
   `Parse`.
3. A file with 65 alias uses, and a file nested 65 deep after expansion,
   return `Parse`; 64 of each loads.
4. A `<<` merge key, a `!!binary` tag and a key `1: a` each return `Parse`.
5. A duplicate key returns `Parse` in YAML and in TOML.
6. A JSON file `{"a":1,"a":2}` loads `a` = `2` (existing behaviour,
   unchanged).
7. YAML `.inf`, TOML `nan` and YAML `18446744073709551616` each return
   `Parse`.
8. TOML `d = 1979-05-27T07:32:00Z` loads as the string
   `"1979-05-27T07:32:00Z"`.

---

## NFR-CFG-0001: Public API returns `Result<T, ConfigError>`; no panics

**Status:** Active  

### Requirement Statement

This item binds all code under `crates/sc-config/src`.

The panic rule for the four library crates of this repository is owned by
[NFR-RUN-0009](../requirements.md). That rule is: code reachable from a public
function MUST NOT use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`,
`unimplemented!`, or panicking `[]` indexing. There is no allowance for a
commented exception. Test code is exempt. This item applies that rule to
`sc-config` and adds the crate-specific entries 5 and 6.

1. Every public function and public method of `sc-config` that can fail MUST
   return `Result<T, ConfigError>`, where `ConfigError` is the crate's public
   typed error enum ([REQ-CFG-0004](requirements.md)). In Rust this is the
   discriminated union the design calls for: the caller receives either the
   value or a typed error and must handle both.
2. No public function or method may return `Option` to signal failure, return
   a boxed or opaque error (`Box<dyn Error>`, `anyhow::Error`), or report
   failure by printing or logging.
3. No code path reachable from a public function or method may panic, for any
   input: any app name, any directory path, any file content, any environment
   content including variables that are not valid Unicode.
4. Code reachable from a public function MUST NOT use `unwrap`, `expect`,
   `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or panicking `[]`
   indexing ([NFR-RUN-0009](../requirements.md)). Where a slice, string, `Vec`
   or `serde_json::Value` is accessed, the code MUST use `get`, pattern
   matching or iterators.
5. Stricter than the repository rule, decided in this document: code reachable
   from a public function MUST NOT use `assert!`, `assert_eq!` or
   `assert_ne!`.
6. Stricter than the repository rule, decided in this document: non-test code
   MUST NOT call `std::env::vars()`, which panics on a variable that is not
   valid Unicode. It MUST use `std::env::vars_os()`.
7. Implementations of standard traits on public types (`Display`, `Debug`,
   `std::error::Error`, `From`) are not "public methods" for entry 1, but
   entries 3, 4 and 5 apply to them.
8. Code inside `#[cfg(test)]` modules and under `crates/sc-config/tests/` is
   exempt from entries 4 and 5.

**Decided:** Only an operation that can fail returns `Result<T, ConfigError>`.
`Loader::new` stores a validated `AppName` plus the caller's directory and
environment, so it returns `Loader`. `AppName::new` can fail and returns
`Result<AppName, ConfigError>`. [NFR-RUN-0009](../requirements.md) requires
`Result` of operations that can fail.

### Rationale

The design states this directly for `sc-config`: every method returns a
discriminated union and nothing panics. Configuration is loaded at the top of
`main`, before logging or any error reporting exists. A panic at that point
prints a Rust backtrace to a user whose actual mistake is a typo in a JSON
file, and an agent driving the program gets output it cannot parse. A typed
error lets the generated `main.rs` print one clear line and return an exit
code.

### Success Criteria

1. `grep -rnE
   "\.unwrap\(\)|\.expect\(|panic!|unreachable!|todo!|unimplemented!|assert(_eq|_ne)?!"
   crates/sc-config/src` prints no line outside `#[cfg(test)]` modules, or
   each remaining match is shown by review to be unreachable from a public
   function. A comment on the line is not grounds for accepting a match.
2. Inspection of every `pub fn` in `crates/sc-config/src` that can fail: the
   return type is `Result<_, ConfigError>`. Standard trait implementations
   are outside this check. `Loader::new` cannot fail and returns `Loader`.
   `AppName::new` can fail and returns `Result<AppName, ConfigError>`.
3. Inspection of code reachable from a public function in
   `crates/sc-config/src` finds no `[` index expression on a slice, string,
   `Vec` or `serde_json::Value`.
4. `grep -rn "env::vars()" crates/sc-config/src` returns no match.
5. A test feeds each of these to a `Loader` and asserts the call returns
   `Err(ConfigError)` and does not panic: an empty `default.json`; a
   `default.json` containing the bytes `FF FE 00`; a `default.json` truncated
   mid-object (`{"a":`); a config directory path that does not exist.
6. A test feeds a `default.json` whose top-level value is an array (`[1,2]`)
   plus override `MY_APP__A=1` for app `my-app` and asserts `Err`, no panic.
7. A test feeds override values `{`, `]`, a 1 MB string of `[` characters, and
   the empty value, and asserts each call returns (`Ok` or `Err`) without
   panicking.
8. `cargo test -p sc-config` reports no test that fails with "panicked".

---

## NFR-CFG-0002: `sc-config` depends only on `serde` and `serde_json`

**Status:** Active  

**Approved amendment (phase e, 2026-11-28; implementation planned in e-1):** when Active, this item is replaced as follows.

- Title: "`sc-config` depends on `serde` and `serde_json`, plus two optional format crates".
- Statement 1: the `[dependencies]` table MUST contain exactly `serde`, `serde_json`, and two optional entries: `serde-saphyr` (`optional = true`, `default-features = false`, features `["deserialize"]`) and `toml` (`optional = true`).
- Statement 2: `[features]` MUST be exactly `default = []`, `yaml = ["dep:serde-saphyr"]` and `toml = ["dep:toml"]`. No other optional dependency and no target-specific dependency table may be added.
- Statements 3 and 4 are unchanged.
- Success criterion 1: the table has those four keys, the two format crates are optional, and there is no `[target.*.dependencies]` table.
- Success criterion 2 is kept for the default-feature build: `cargo tree -p sc-config -e normal --depth 1` lists only `serde` and `serde_json`.
- New success criterion 2a: `cargo tree -p sc-config -e normal --depth 1 --all-features` lists only `serde`, `serde_json`, `serde-saphyr` and `toml`.
- Success criterion 3 runs twice, without and with `--all-features`, so no forbidden name (`sc-observability`, `sc-observability-otlp`, `tokio`, `sc-transport`, `sc-command`, `sc-runtime`, `thiserror`, `anyhow`) arrives through the format crates' own dependencies.
- New consequence: cargo unifies features across one build, so when one crate in a build enables `yaml` or `toml`, every crate in that build that uses `sc-config` gets that parser. Only parser code is added; no runtime, thread or I/O changes.

### Requirement Statement

This item binds `crates/sc-config/Cargo.toml`. It is the owner of the list of
third-party crates `sc-config` may depend on. The edges between the crates of
this workspace, the forbidden edges, and the boundary manifest under
`boundaries/sc-config/` that encodes them are owned by
[REQ-RUN-0005](../requirements.md), which refers to this item for the
third-party list.

1. The `[dependencies]` table of `crates/sc-config/Cargo.toml` MUST contain
   exactly two entries: `serde` and `serde_json`.
2. `[dependencies]` MUST NOT contain optional dependencies or
   target-specific dependency tables that add a third crate.
3. The `ConfigError` type MUST be written by hand. `thiserror` and `anyhow`
   MUST NOT be added.
4. The forbidden edges of `sc-config` are `sc-observability`,
   `sc-observability-otlp` (the OTel export crate of `sc-observability`),
   `tokio`, `sc-transport`, `sc-command` and `sc-runtime`. The obligation,
   and the `forbidden_edges` entries of the boundary manifest that
   `sc-lint-boundary` checks, are stated in
   [REQ-RUN-0005](../requirements.md). This item adds only the `cargo tree`
   check in criterion 3.

**Decided:** `[dev-dependencies]` is empty. Tests create a private directory
under `std::env::temp_dir` and remove it when the test ends. No third test
crate is added.

### Rationale

The design lists exactly `serde` and `serde_json` as the dependencies of
`sc-config` and states that `sc-observability` and its OTel export crate stay
independent of `sc-config`.
`sc-config` is the first thing a program calls and is linked into every CLI as
well as every daemon. A configuration crate that pulled in an async runtime or
a logging stack would add compile time and binary size to every small tool
that only wants to read a JSON file, and would make initialisation order
circular: logging is configured from the values this crate loads.

### Success Criteria

1. Inspection of `crates/sc-config/Cargo.toml`: the `[dependencies]` table has
   the keys `serde` and `serde_json` and no others, and the file has no
   `[target.*.dependencies]` table.
2. `cargo tree -p sc-config -e normal --depth 1` lists `serde` and
   `serde_json` as the only direct dependencies.
3. `cargo tree -p sc-config -e normal --prefix none` prints no line beginning
   with `<name> ` (the crate name followed by a space) for each of these
   names: `sc-observability`, `sc-observability-otlp`, `tokio`,
   `sc-transport`, `sc-command`, `sc-runtime`, `thiserror`, `anyhow`. The
   match is on the start of the line because the first line of the output
   holds the checkout path, which may itself contain `sc-runtime`.
4. The boundary manifest under `boundaries/sc-config/` and the
   `sc-lint-boundary` run are checked by the criteria of
   [REQ-RUN-0005](../requirements.md).

---

## NFR-CFG-0003: `sc-config` API is synchronous in v0.1

**Status:** Active  

### Requirement Statement

This item binds all code under `crates/sc-config/src` for the first release
(v0.1).

1. Every public function and method of `sc-config` MUST be synchronous. A call
   to `load` or `Loader::load` reads the files, applies the overrides,
   deserialises, and returns on the calling thread.
2. The crate MUST NOT contain an `async fn`, an `.await`, or a public function
   that returns a `Future`.
3. The crate MUST NOT watch files for changes.
4. The crate MUST NOT reload configuration after a load has returned.
5. The crate MUST NOT offer change notification: no callbacks, channels or
   subscriptions.
6. The crate MUST NOT spawn threads or tasks.
7. Automatic reloading, change notification and async interop are out of
   scope for v0.1. If they are built later they SHOULD go into a separate
   crate, possibly named `sc-config-tokio`, that depends on `sc-config`.

### Rationale

The design records automatic reloading, change notification and async interop
as a note for later, possibly as a separate `sc-config-tokio` crate, and
states they are not in the initial plan. Building them now would bring an
async runtime and a file watcher into every program that reads its
configuration once at start-up, which is every current user. A synchronous
function can be called from `main` before a runtime exists and from inside an
async `main` alike.

### Success Criteria

1. `grep -rnE "async fn|\.await|impl Future|dyn Future" crates/sc-config/src`
   returns no match.
2. `grep -rn "thread::spawn" crates/sc-config/src` returns no match, and
   `grep -nE "tokio|async-std|futures|notify" crates/sc-config/Cargo.toml`
   returns no match.
3. A test calls `Loader::load` from a plain `#[test]` function with no async
   runtime and asserts it returns `Ok`.
4. A test loads, then rewrites `default.json` with a different value, and
   asserts the value returned by the first load is unchanged and that a second
   explicit load returns the new value.
