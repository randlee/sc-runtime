# `sc-config` Requirements

**ID Range:** REQ-CFG-0001 through REQ-CFG-0012; NFR-CFG-0001 through NFR-CFG-0003  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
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

`sc-config` gives any Rust program its configuration: JSON files, and YAML
and TOML files behind optional features, with environment-variable overrides,
deserialised into the caller's own serde types.
It is useful on its own, outside any sc-runtime daemon. In a generated project
both the daemon and the CLI use it to load the same config files, which is how
they agree on the endpoint and the instance root.

## ID Ranges

| Range | Area | Status |
|---|---|---|
| REQ-CFG-0001 through REQ-CFG-0004 | Requirements | Active |
| REQ-CFG-0005 through REQ-CFG-0009 | Requirements: layered engine ([ADR-CFG-0004](architecture.md)) | Active |
| REQ-CFG-0010 | Requirements: standard layer order ([ADR-CFG-0005](architecture.md)) | Active |
| REQ-CFG-0011 through REQ-CFG-0012 | Requirements: YAML and TOML file formats (phase e) | Active |
| NFR-CFG-0001 through NFR-CFG-0003 | Non-functional requirements | Active |

---

## REQ-CFG-0001: `load` merges `default.json` and `local.json`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: The crate is the `sc-config` crate (`crates/sc-config`). `load` is the function of the crate with the signature `pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>`. `app` is the argument of `load`, an `sc_config::AppName`. `AppName` is the type `sc_config::AppName` of an application name ([REQ-CFG-0002](requirements.md)). `T` is the type parameter of `load`. `ConfigError` is the public error enum of the crate and the error type of `load` ([REQ-CFG-0004](requirements.md)). A config file is `config/default.json` or `config/local.json`. The `default.json` value is the `serde_json::Value` parsed from `config/default.json`. The `local.json` value is the `serde_json::Value` parsed from `config/local.json`. `merge(base, overlay)` is the merge function that this record decides, where `base` is its first argument and `overlay` is its second argument. `base[key]` is the value of the key `key` in `base` and `overlay[key]` is the value of the key `key` in `overlay`. The merged value is the value that `load` gets when `load` merges the `local.json` value over the `default.json` value. The environment-variable prefix is the app name with every ASCII lower-case letter upper-cased and every `-` replaced by `_`, followed by `__` ([REQ-CFG-0002](requirements.md)). The environment-variable overrides of app `app` are the environment variables whose name starts with the environment-variable prefix of `app` ([REQ-CFG-0002](requirements.md)). The final value is the merged value after the environment-variable overrides are applied.

This item covers the file layer of the `sc-config` crate (`crates/sc-config`).
The design fixes the two file names and that `local.json` is gitignored. The
merge rules below are decided in this document. `Loader` runs these rules on
the layered engine without changing them ([REQ-CFG-0008](requirements.md)).

`app` is an `sc_config::AppName`. Callers construct it with `AppName::new` or
`TryFrom<&str>`. A name that is empty, longer than 64 bytes, or outside ASCII
letters, digits, `-`, and `_` fails in that constructor with
`ConfigError::InvalidName` and stable code `APP.INVALID_NAME`. It does not
reach `load`. Display is `as_str` or `AsRef<str>`.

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

**MUST statements:**

- The crate MUST export the function `pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>`.
- `load` MUST read `config/default.json`, resolved against the current working directory of the process.
- `config/default.json` MUST exist.
- When `config/default.json` does not exist, `load` MUST return the `ConfigError` variant for a missing default file ([REQ-CFG-0004](requirements.md)).
- When `config/local.json` exists, `load` MUST read `config/local.json` from the same directory as `config/default.json`.
- When `config/local.json` is absent, the result of `load` MUST be built from `config/default.json` alone.
- `load` MUST read each config file as bytes.
- `load` MUST parse each config file as one JSON document into a `serde_json::Value` (`serde_json::from_slice`).
- `load` MUST merge the `local.json` value over the `default.json` value with the function `merge(base, overlay)`.
- After the merge, `load` MUST apply the environment-variable overrides of app `app` to the merged value.
- The environment-variable overrides of app `app` MUST take precedence over both config files ([REQ-CFG-0002](requirements.md)).
- `load` MUST deserialise the final value into `T` with `serde_json::from_value::<T>`.
- `load` MUST deserialise the final value into `T` exactly once.
- The `app` argument MUST select only the environment-variable prefix.
- When `base` is a JSON object and `overlay` is a JSON object, `merge(base, overlay)` MUST return an object that holds every key of `base`.
- When `base` is a JSON object and `overlay` is a JSON object, `merge(base, overlay)` MUST return an object that holds every key of `overlay`.
- When `base` is a JSON object and `overlay` is a JSON object, a key present in both `base` and `overlay` MUST have the value `merge(base[key], overlay[key])` in the result of `merge(base, overlay)`.
- When `overlay` is a string, number, boolean, array or `null`, `merge(base, overlay)` MUST return `overlay`, whatever `base` is.
- `merge(base, overlay)` MUST replace an array whole.
- When `overlay` is `null`, `merge(base, overlay)` MUST replace the value with `null`.
- When `base` is a string, number, boolean, array or `null` and `overlay` is a JSON object, `merge(base, overlay)` MUST return `overlay`.
- The precedence of the inputs of `load` MUST be, lowest to highest: `config/default.json`, `config/local.json`, environment variables.

**MUST NOT statements:**

- The type `AppName` MUST NOT implement `Deref`.
- `load` MUST NOT treat an absent `config/local.json` as an error.
- The `app` argument MUST NOT change which files `load` reads.
- `load` MUST NOT write any file.
- `load` MUST NOT create any file.
- `load` MUST NOT modify any file.
- `merge(base, overlay)` MUST NOT merge array elements.
- `merge(base, overlay)` MUST NOT append array elements.
- `merge(base, overlay)` MUST NOT delete the key when `overlay` is `null`.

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
   files are read (the bullets on the `app` argument).

---

## REQ-CFG-0002: Environment overrides named `APP__KEY__KEY`

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: The app name, also written application name, is the name given as `app` to `load` ([REQ-CFG-0001](requirements.md)). The prefix is the environment-variable prefix that the app name selects ([REQ-CFG-0001](requirements.md)). The encoded name of a variable is the variable name's encoded bytes. A matching variable is a variable whose encoded name starts with the prefix. An override is an environment variable that changes a value of the document, as the naming scheme, the value parsing and the path rules of this item decide. The document is the `serde_json::Value` produced by merging `config/default.json` and `config/local.json` ([REQ-CFG-0001](requirements.md)). The caller's type is the type `T` that `load` deserialises the final value into ([REQ-CFG-0001](requirements.md)). A segment is one of the parts that the split of the name after the prefix gives. The key path `k1, k2, ..., kn` is the list of keys at which an override is applied. The override value is the JSON value used for an override after the variable's value is parsed. The walk is the pass that starts at the document root and steps through each of `k1` to `k(n-1)`. The current value is the value the walk is at. The last object is the object at which the walk ends. The load is the run of `load` ([REQ-CFG-0001](requirements.md)) or of `Loader` ([REQ-CFG-0008](requirements.md)) that applies the overrides. `ConfigError` is the public error enum of the `sc-config` crate ([REQ-CFG-0004](requirements.md)). The cannot-be-applied failure is the `ConfigError` variant for an override that cannot be applied ([REQ-CFG-0004](requirements.md)). `AppName::new` is a constructor of `sc_config::AppName` ([REQ-CFG-0001](requirements.md)).

This item covers the environment layer of the `sc-config` crate
(`crates/sc-config`). The design fixes only that JSON config files have
environment-variable overrides. The naming scheme, the value parsing and the
path rules below are decided in this document. `Loader` runs these rules on
the layered engine without changing them ([REQ-CFG-0008](requirements.md)).

Variable name. App `my-app` gives prefix `MY_APP__`. `_` is already that
character, so `my_app` yields the same prefix. `AppName::env_prefix` is
the function that implements this rule. Empty segments, application order,
and non-Unicode names or values are decided below.
`OTHER_APP__DAEMON__PORT` and `MY_APP_DAEMON_PORT` (single underscores) are
both ignored for app `my-app`.
`MY_APP__DAEMON__MAX_CONNECTIONS` addresses key `max_connections` inside
object `daemon`. A single `_` is part of the key.

A key that contains an ASCII upper-case letter, or that contains `__`,
cannot be addressed by an override. Array elements cannot be addressed; an
array is overridden whole.

Value. `8080` is a number, `true` is a boolean, `null` is JSON null, `["a"]`
is an array, `{"x":1}` is an object and `"8080"` (with the quotes) is the
string `8080`. When parsing fails, `debug` becomes `"debug"`, `0.0.0.0`
becomes `"0.0.0.0"` and the empty value becomes `""`.

Empty segments. `MY_APP__`, `MY_APP__A____B`, and `MY_APP__A__` each return
that variant and carry the variable name.

Order. A name that is a byte-prefix of another is applied first, so
`MY_APP__DAEMON__PORT` wins over `MY_APP__DAEMON` on the keys the longer path
sets.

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

**MUST statements:**

- Overrides MUST be applied to the document before the document is deserialised into the caller's type.
- The prefix MUST be the app name with every ASCII lower-case letter upper-cased and every `-` replaced by `_`, followed by `__` (two underscores).
- A variable MUST be treated as an override if and only if the encoded name of the variable starts with the prefix.
- The comparison of the encoded name of a variable with the prefix MUST be exact and case-sensitive.
- Every variable whose name does not start with the prefix MUST be ignored, whatever the value of the variable.
- The part of the variable name after the prefix MUST be split at every non-overlapping occurrence of `__`, scanning left to right (Rust `str::split("__")`).
- Each segment MUST be converted to ASCII lower case.
- The key path MUST be the segments converted to ASCII lower case, in order.
- The value of a matching variable MUST be parsed with `serde_json::from_str::<serde_json::Value>`.
- If parsing of the value of a matching variable succeeds, the parsed JSON value MUST be used.
- If parsing of the value of a matching variable fails, the value MUST be used unchanged as a JSON string.
- Starting at the document root, for each of `k1` to `k(n-1)`, if the current value is an object that lacks the key, an empty object MUST be created at that key.
- After each of `k1` to `k(n-1)`, the walk MUST move to the value at that key.
- If the current value at any step of the walk, including the root, is not an object (the current value is a string, number, boolean, array or `null`), the load MUST fail with the `ConfigError` variant for an override that cannot be applied ([REQ-CFG-0004](requirements.md)).
- At the last object, key `kn` MUST be set to the override value.
- An existing value at `kn` MUST be replaced whole, whatever the type of the existing value.
- Overrides MUST take precedence over `config/default.json`.
- Overrides MUST take precedence over `config/local.json`.
- An application name MUST be an `sc_config::AppName`.
- `AppName::new` MUST accept only a string whose characters are all ASCII `A-Z`, `a-z`, `0-9`, `-` or `_`.
- `AppName::new` MUST accept only a string whose length is 1 through 64 bytes.
- Every string that `AppName::new` does not accept MUST give `ConfigError::InvalidName` with code `APP.INVALID_NAME`.
- The file `tests/fixtures/app-name-vectors.json` MUST be the only accept and reject list for application names.
- An empty path segment MUST give the cannot-be-applied failure (`ConfigError::Override`, code `CFG.OVERRIDE`).
- The `ConfigError::Override` returned for each of the variables `MY_APP__`, `MY_APP__A____B` and `MY_APP__A__` MUST carry the variable name.
- Matching variables MUST be applied in ascending order of the variable name's encoded bytes.
- When the encoded name of a variable starts with the prefix and the name or the value of that variable is not valid Unicode, the load MUST return `ConfigError::NonUnicode` (code `CFG.NON_UNICODE`).
- The `ConfigError::NonUnicode` returned for a variable MUST carry the name of that variable as `OsString`.
- A variable whose name is not valid Unicode and does not start with the prefix MUST be ignored.

**MUST NOT statements:**

- A single `_` MUST NOT separate segments.
- The document MUST NOT be silently restructured.
- An override value that is an object MUST NOT be merged with the existing value at `kn`.
- An application name MUST NOT be a free `&str`.
- A variable whose name gives an empty path segment MUST NOT be ignored.
- Process-environment order MUST NOT be used to order the application of matching variables.
- The load MUST NOT panic ([NFR-CFG-0001](requirements.md)).
- The load MUST NOT apply a lossy conversion ([NFR-CFG-0001](requirements.md)).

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
**Version:** 1.0.0  

### Requirement Statement

Definitions: The crate is the `sc-config` crate (`crates/sc-config`). `Loader` is the public type of the crate that this item covers. The app name is the `sc_config::AppName` that selects the environment-variable prefix ([REQ-CFG-0001](requirements.md)). The config directory is the filesystem path that the caller gives a `Loader`. The environment source is the input of (variable name, value) pairs that the caller gives a `Loader`. The process environment is the environment of the running process, which is global to that process. An override is an environment variable whose name starts with the prefix of the app name ([REQ-CFG-0002](requirements.md)). The free function `load` is the function `load::<T>(app)` that the crate exports ([REQ-CFG-0001](requirements.md)). The file merge is the merge of the `local.json` value over the `default.json` value with the function `merge(base, overlay)` ([REQ-CFG-0001](requirements.md)). The override rules are the naming scheme, the value parsing and the path rules for overrides ([REQ-CFG-0002](requirements.md)). `T` is the type parameter of `Loader::load` and of the free function `load`. `ConfigError` is the error type that `Loader::load` and the free function `load` return. `Loader::new` is the constructor of `Loader`.

This item covers the `Loader` type of the `sc-config` crate
(`crates/sc-config`).

The environment source may be built in memory, for example from a `Vec` of
pairs.

`std::env::vars` panics when any variable is not valid Unicode.

Setting the environment or the working directory of a child process with
`std::process::Command::env` and `std::process::Command::current_dir` is
allowed, because it does not change the state of the test process.

The repository-wide rule is [NFR-RUN-0005](../requirements.md): non-test code
contains no such literal, and every test that writes files uses its own
temporary directory. Extending the literal-path ban to this crate's test code
is decided in this document.

Using `./config` and the process environment as the defaults of `load` is
decided in this document; the design fixes only the file names
`config/default.json` and `config/local.json`. The call takes
`AppName::new("my-app")`.

Environment pairs are `OsString` so a non-Unicode value is reported instead
of panicking.

**MUST statements:**

- The crate MUST export a public type `Loader`.
- A `Loader` MUST be given the app name explicitly by the caller.
- A `Loader` MUST be given the config directory, a filesystem path, explicitly by the caller.
- A `Loader` MUST be given the environment source explicitly by the caller.
- The environment source MUST be an iterator of (variable name, value) pairs supplied by the caller.
- `Loader` MUST expose `Loader::load::<T>()` for any `T: serde::de::DeserializeOwned`.
- `Loader::load::<T>()` MUST return `Result<T, ConfigError>`.
- `Loader::load` MUST read `default.json` from the given config directory.
- `Loader::load` MUST read `local.json` from the given config directory.
- `Loader::load` MUST take overrides from the given environment source.
- `Loader::load` MUST apply the same file merge ([REQ-CFG-0001](requirements.md)) as the free function `load`.
- `Loader::load` MUST apply the same override rules ([REQ-CFG-0002](requirements.md)) as the free function `load`.
- The free function `load::<T>(app)` MUST be the convenience form.
- The free function `load::<T>(app)` MUST behave exactly as a `Loader` given app name `app`, the directory `config` resolved against the current working directory, and the process environment.
- When reading the process environment, the free function `load` MUST use `std::env::vars_os`.
- Tests under `crates/sc-config` MUST obtain their directories from a temporary-directory API.
- The crate MUST provide the constructor `Loader::new(app: AppName, config_dir: PathBuf, environment: Vec<(OsString, OsString)>) -> Loader`.
- `Loader::new` MUST store the arguments `app`, `config_dir` and `environment`.
- The free function `load` MUST return `Result<T, ConfigError>`.

**MUST NOT statements:**

- `Loader::load` MUST NOT read `default.json` or `local.json` from any place other than the given config directory.
- `Loader::load` MUST NOT take overrides from any place other than the given environment source.
- `Loader::load` MUST NOT read the process environment.
- The free function `load` MUST NOT use `std::env::vars`.
- Code in the crate, in `src/` or in tests, MUST NOT call `std::env::set_var`.
- Code in the crate, in `src/` or in tests, MUST NOT call `std::env::remove_var`.
- Code in the crate, in `src/` or in tests, MUST NOT call `std::env::set_current_dir`.
- A file under `crates/sc-config`, code or tests, MUST NOT contain a literal temporary-directory path (`/tmp/`).
- A file under `crates/sc-config`, code or tests, MUST NOT contain a literal home-directory path (`/home/`, `/Users/`).
- `Loader::new` MUST NOT return `Result`.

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
5. An integration test covers the free function `load` (the bullets on the convenience form
   `load::<T>(app)` and on how `load` reads the process environment). It
   writes `config/default.json` with content `{"a":0}` under a temporary
   directory `D`. It starts a helper executable with `std::process::Command`,
   with `.current_dir(D)` and `.env("MY_APP__A", "1")`. The helper calls
   `sc_config::load::<serde_json::Value>` for `AppName::new("my-app")` and prints the result as
   JSON on standard output. The test asserts the printed value is `{"a":1}`.
   How the helper executable is built (for example a test-only binary target
   of the crate) is left to the implementation.
6. An integration test covers the bullets on where `Loader::load` takes
   overrides from and on the process environment. It starts a helper executable the same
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
    fixed temporary or home path in code or tests (the bullets on literal
    temporary-directory and home-directory paths).

---

## REQ-CFG-0004: `ConfigError` variants name the file or variable at fault

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `ConfigError` is the public error enum of the `sc-config` crate (`crates/sc-config`). Failure 1 is the failure where a required file does not exist. The required file for `load` and `Loader` is `default.json` in the config directory. Failure 2 is the failure where `default.json` or `local.json` exists but cannot be read (for example permission denied, or the path is a directory). Failure 3 is the failure where a file's content is not valid in the format its `FileSource` parses ([REQ-CFG-0011](requirements.md)), which includes content that is not valid UTF-8. Failure 4 is the failure where an environment override cannot be applied because its key path passes through a value that is not a JSON object. Failure 5 is the failure where the merged document does not deserialise into the caller's type `T`. The failure 1 variant, the failure 2 variant, the failure 3 variant, the failure 4 variant and the failure 5 variant are the variants of `ConfigError` for failure 1, failure 2, failure 3, failure 4 and failure 5.

This item covers the public error enum `ConfigError` of the `sc-config` crate
(`crates/sc-config`). It is the error type of `load` and of `Loader::load`.
The variants added to it, and its `#[non_exhaustive]` attribute, are stated in
[REQ-CFG-0009](requirements.md).

The failure 2 variant SHOULD also carry the underlying `std::io::Error` or
its `std::io::ErrorKind`.

Failure 5 lists contributing files and variables because the type mismatch
is found in the merged document, where the origin of a value is no longer
known.

Stable codes and recovery steps are the error inventory in
[ADR-CFG-0001](architecture.md).

**MUST statements:**

- `ConfigError` MUST have one distinct variant for each of failure 1, failure 2, failure 3, failure 4 and failure 5.
- The failure 1 variant MUST carry the full path that was looked for as a typed field, not only inside a message string.
- The failure 2 variant MUST carry the file path as a typed field, not only inside a message string.
- The failure 3 variant MUST carry the file path as a typed field, not only inside a message string.
- The failure 3 variant MUST carry, as a typed field and not only inside a message string, the line reported by the parser of the format that the file's `FileSource` parses.
- The failure 3 variant MUST carry, as a typed field and not only inside a message string, the column reported by the parser of the format that the file's `FileSource` parses.
- For JSON, the line that the failure 3 variant carries MUST be `serde_json::Error::line()`.
- For JSON, the column that the failure 3 variant carries MUST be `column()` of the `serde_json::Error`.
- The failure 4 variant MUST carry the full environment variable name as a typed field, not only inside a message string.
- The failure 5 variant MUST carry the message of the `serde_json::Error` as a typed field, not only inside a message string.
- The failure 5 variant MUST carry the paths of the files that were read as a typed field, not only inside a message string.
- The failure 5 variant MUST carry the names of the environment variables that were applied as a typed field, not only inside a message string.
- A `local.json` that exists but cannot be read MUST produce failure 2.
- Failure 1 and failure 2 MUST be distinct variants.
- "File not found" for a required file MUST be failure 1.
- Every I/O error other than "file not found" for a required file MUST be failure 2.
- `ConfigError` MUST implement `std::fmt::Debug`.
- `ConfigError` MUST implement `std::fmt::Display`.
- `ConfigError` MUST implement `std::error::Error`.
- The `Display` text of every variant MUST contain the file path or the variable name that the variant carries.
- The `Display` text of failure 3 MUST contain the line.
- The `Display` text of failure 3 MUST contain the column.
- The failure 1 variant MUST be `MissingDefault { path }`.
- The failure 2 variant MUST be `Read { path, source }`.
- The `source` field of `Read { path, source }` MUST be `std::io::Error`.
- The failure 3 variant MUST be `Parse { path, line, column, message }`.
- The failure 4 variant MUST be `Override { variable }`.
- The failure 5 variant MUST be `Deserialize { message, files, variables }`.
- `ConfigError` MUST have the variant `InvalidName { name }` for name construction.
- The variant `InvalidName { name }` MUST have the code `APP.INVALID_NAME`.
- `ConfigError` MUST have the variant `NonUnicode { variable }` for a prefix-matching non-Unicode environment entry.

**MUST NOT statements:**

- A missing `local.json` MUST NOT produce an error.
- A `local.json` that exists but cannot be read MUST NOT be skipped.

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: A source is a value that implements the `LayerSource` trait. `Layers` is the stack that `Layers::new()` creates and to which `Layers::push(source)` adds sources. `Layer` is the type that `Layer::new(source: Source, value)` builds and that a source's `load` returns inside `Result<Option<Layer>, ConfigError>`. A layer is one `Layer` value. The highest layer is the layer of the source that `Layers::push` added last. The lowest layer is the layer of the source that `Layers::push` added first. The value accumulated so far, also called the accumulated value, is the value accumulated from the layers below. `Ok(None)` is the result of a source's `load` that means the source is absent and contributes nothing. `merge` is the function `merge(base, overlay)` that [REQ-CFG-0001](requirements.md) defines. `Resolved` is the type that `Layers::resolve()` returns. The final value is the accumulated value when `Layers::resolve()` has folded every layer. `T` is the caller's type that the final value is deserialised into. `Source` is the type `Source { kind, name }` ([REQ-CFG-0007](requirements.md)). `ConfigError` is the public error enum of the `sc-config` crate ([REQ-CFG-0004](requirements.md)). `Deserialize` is the `ConfigError` variant `Deserialize { message, files, variables }` ([REQ-CFG-0004](requirements.md)). A deserialise failure is the failure in which the merged document does not deserialise into the caller's type `T` ([REQ-CFG-0004](requirements.md)).

This item covers the layered engine of `sc-config` (`crates/sc-config`):
`Layers`, the `LayerSource` trait and `Layer`. `Loader`
([REQ-CFG-0008](requirements.md)) and `StandardLayers`
([REQ-CFG-0010](requirements.md)) are stacks built on it; the crate has no
other load pipeline ([ADR-CFG-0004](architecture.md)).

The `LayerSource` trait:

```rust
pub trait LayerSource {
    fn load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>;
}
```

`base` is the value accumulated from the layers below, read-only.
`Ok(None)` means the source is absent and contributes nothing.

`Layer::new(source: Source, value)` builds a layer; `source` is what
provenance reports for all its leaves ([REQ-CFG-0007](requirements.md)).
`EnvSource` attributes each leaf to its own variable internally; the
variables applied and the files read come from those sources.
A key path is a list of string segments; criteria write it as
`["a","b"]`.

**MUST statements:**

- `LayerSource` MUST be a public trait.
- The trait `LayerSource` MUST be object-safe.
- The trait `LayerSource` MUST be unsealed.
- The trait `LayerSource` MUST declare the method `fn load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>`.
- `Layer::new(source: Source, value)` MUST build a layer.
- `Layers::new()` MUST create an empty stack.
- `Layers::push(source)` MUST add `source` as the new highest layer.
- Precedence among the layers of a `Layers` stack MUST be push order.
- `Layers::resolve()` MUST call the `load` of each source once.
- `Layers::resolve()` MUST call the `load` of the sources lowest first.
- `Layers::resolve()` MUST pass the value accumulated so far to the `load` of each source.
- `Layers::resolve()` MUST skip a source whose `load` returns `Ok(None)`.
- `Layers::resolve()` MUST return the first `Err` of a source's `load` unchanged.
- `Layers::resolve()` MUST fold each layer onto the accumulated value with `merge` from [REQ-CFG-0001](requirements.md).
- `Layers::resolve()` MUST start from the value `{}`.
- `Layers::resolve()` MUST return a `Resolved`.
- On a deserialise failure, `Deserialize.files` MUST list the files that contributed (REQ-CFG-0004 criterion 7).
- On a deserialise failure, `Deserialize.variables` MUST list the variables that contributed (REQ-CFG-0004 criterion 7).
- `Layers::load::<T>()` MUST equal `Layers::resolve()` followed by `Resolved::deserialize::<T>()`.
- `Resolved::deserialize::<T>()` MUST call `serde_json::from_value::<T>` once on the final value.

**MUST NOT statements:**

- A layer MUST NOT be deserialised into `T` on its own ([ADR-CFG-0002](architecture.md) item 4).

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `FileSource`, `EnvSource` and `ValueSource` are the three sources `sc-config` ships. `LayerSource` is the public trait with the method `load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>` ([REQ-CFG-0005](requirements.md)). `base` is the value accumulated from the layers below, read-only ([REQ-CFG-0005](requirements.md)). `Ok(None)` is the result of `LayerSource::load` that means the source is absent and contributes nothing ([REQ-CFG-0005](requirements.md)). A key path is a list of string segments ([REQ-CFG-0005](requirements.md)). An accepted path is one of the key paths given to `.accepts(paths)`. `ConfigError` is the public error enum of `sc-config` ([REQ-CFG-0004](requirements.md)). `CFG.OVERRIDE` is the code of `ConfigError::Override`, the failure for an override that cannot be applied ([REQ-CFG-0002](requirements.md)). The prefix is the first argument of `EnvSource::new`. The explicit `Vec<(OsString, OsString)>` is the `environment` argument of `EnvSource::new`. A matched variable is a variable in the explicit `Vec<(OsString, OsString)>` whose name the prefix matches. A prefixed variable is the same as a matched variable. An alias is what `.alias(variable, path)` adds to an `EnvSource`. An alias variable is the variable an alias names. An overridden path is a key path that an `EnvSource` override sets. Provenance is the report of the `Source` of each leaf of a layer ([REQ-CFG-0005](requirements.md)). `Loader` is the `sc-config` type that runs the rules of [REQ-CFG-0001](requirements.md) and [REQ-CFG-0002](requirements.md) on the layered engine. `app.env_prefix()` is the call of `AppName::env_prefix`, the function that builds the prefix from the app name ([REQ-CFG-0002](requirements.md)).

This item covers the three sources `sc-config` ships. Each implements
`LayerSource` ([REQ-CFG-0005](requirements.md)).

The consumer gives the prefix, for example `DECIDR_` or `MY_APP__`. `Loader`
passes `app.env_prefix()`, so its behaviour is unchanged. `ValueSource` is for
defaults and parsed command-line flags.

**MUST statements:**

- `FileSource::new(path)` MUST read one file.
- `FileSource::new(path)` MUST parse the file by the extension of the file, as [REQ-CFG-0011](requirements.md) states.
- A `FileSource` for a `.json` file MUST keep the parsing and error rules of [REQ-CFG-0001](requirements.md).
- A `FileSource` for a `.json` file MUST keep the parsing and error rules of [REQ-CFG-0004](requirements.md).
- A `FileSource` whose path exists but is not a regular file MUST return `ConfigError::Read`.
- A `FileSource` without `.optional()` MUST return `ConfigError::MissingDefault { path }` when the file is absent.
- A `FileSource` with `.optional()` MUST return `Ok(None)` when the file is absent.
- A `FileSource` with `.accepts(paths)` MUST return `ConfigError::UnknownKey { path, key }` for a leaf outside the given key paths.
- A `FileSource` with `.accepts(paths)` MUST treat a leaf as inside an accepted path when the path of the leaf equals the accepted path or lies under the accepted path.
- A `FileSource` without `.accepts` MUST allow every key.
- `EnvSource::new(prefix: impl Into<String>, environment)` MUST take the prefix exactly as the consumer gives the prefix.
- `EnvSource` MUST match the prefix literally against each variable name in the explicit `Vec<(OsString, OsString)>`.
- `EnvSource` MUST turn the rest of the name of a matched variable into a key path exactly as in [REQ-CFG-0002](requirements.md), in the rules that follow its rules on which variables are overrides, with the same splitting on `__`.
- `EnvSource` MUST parse the value of a matched variable exactly as in [REQ-CFG-0002](requirements.md), in the rules that follow its rules on which variables are overrides, with the same JSON or string parsing.
- `EnvSource` MUST apply matched variables in the same order as in [REQ-CFG-0002](requirements.md), in the rules that follow its rules on which variables are overrides.
- `EnvSource` MUST return the same errors as in [REQ-CFG-0002](requirements.md), in the rules that follow its rules on which variables are overrides.
- An `EnvSource` with an empty prefix MUST match every variable.
- `Loader` MUST pass `app.env_prefix()` as the prefix.
- `.alias(variable, path)` of `EnvSource` MUST map one exact variable name to a key path.
- `EnvSource` MUST parse the value of an alias variable with the same value parsing as the value of a prefixed variable.
- `EnvSource` MUST apply aliases after prefixed variables.
- `EnvSource` MUST apply aliases in ascending byte order of the variable name.
- An `EnvSource` override through a non-object in `base` MUST fail with `CFG.OVERRIDE`, as in [REQ-CFG-0002](requirements.md).
- `EnvSource` MUST replace each overridden path whole.
- `EnvSource` MUST report each overridden path in provenance under the variable that set the overridden path.
- `ValueSource::new(source, value)` MUST contribute a caller-built `serde_json::Value`.

**MUST NOT statements:**

- `EnvSource` MUST NOT read the process environment.
- `sc-config` MUST NOT parse command lines.

### Rationale

These are the sources the template and sc-agent use. An environment value
and a file value for the same setting reach `T` the same way, through the
one merged value. YAML and TOML are built-in behind the `yaml` and `toml`
features ([REQ-CFG-0011](requirements.md)); other formats and naming schemes
are a consumer's own `LayerSource`. `accepts` is sc-agent's per-file key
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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `Resolved` is what `Layers::resolve()` returns ([REQ-CFG-0005](requirements.md)). A leaf is a scalar, an array, `null` or an empty object of the merged value. `Source` is the type `Source { kind, name }`, and `Layer::new(source: Source, value)` takes one as what provenance reports for all the leaves of that layer ([REQ-CFG-0005](requirements.md)). `SourceKind` is the type `SourceKind { File, Env, Flag, Default, Custom(String) }`. A layer is what `Layer::new(source: Source, value)` builds ([REQ-CFG-0005](requirements.md)). A layer is higher than another layer when `Layers::push(source)` added its source later, because `Layers::push(source)` adds a source as the new highest layer ([REQ-CFG-0005](requirements.md)). A key path is a list of string segments ([REQ-CFG-0005](requirements.md)). An environment leaf is a leaf that `EnvSource` set, and `EnvSource` attributes each leaf to its own variable ([REQ-CFG-0005](requirements.md)). `ResolvedRow` is the row type `ResolvedRow { path, source, value }` that `Resolved::rows()` returns.

This item covers the provenance in `Resolved`
([REQ-CFG-0005](requirements.md)).

A consumer's own kind uses `Custom`.

**MUST statements:**

- The type `Source { kind, name }` MUST be public.
- The type `Source` MUST carry the attribute `#[non_exhaustive]`.
- The type `Source` MUST implement `Clone`.
- The type `Source` MUST implement `Eq`.
- The type `Source` MUST implement `Display`.
- The type `Source` MUST implement `Serialize`.
- The type `SourceKind { File, Env, Flag, Default, Custom(String) }` MUST be public.
- The type `SourceKind` MUST carry the attribute `#[non_exhaustive]`.
- The type `SourceKind` MUST implement `Clone`.
- The type `SourceKind` MUST implement `Eq`.
- The type `SourceKind` MUST implement `Display`.
- The type `SourceKind` MUST implement `Serialize`.
- `Source::file` MUST build a `Source`.
- `Source::env` MUST build a `Source`.
- `Source::flag` MUST build a `Source`.
- `Source::default` MUST build a `Source`.
- `Source::custom` MUST build a `Source`.
- `Resolved::rows()` MUST return every leaf as a `ResolvedRow { path, source, value }`.
- The type `ResolvedRow` MUST implement `Serialize`.
- The type `ResolvedRow` MUST carry the attribute `#[non_exhaustive]`.
- `Resolved::rows()` MUST return its rows sorted by `path`.
- The `path` of a `ResolvedRow` MUST be the segments of the leaf of that row.
- The `source` of a `ResolvedRow` MUST be the source of the highest layer that set the leaf of that row.
- The `source` of a `ResolvedRow` for an environment leaf MUST name the variable of that leaf.
- The `value` of a `ResolvedRow` MUST be the JSON value of the leaf of that row.

**MUST NOT statements:**

- `Resolved::rows()` MUST NOT return a row for a leaf replaced by a higher layer.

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `Loader` is the public type of the `sc-config` crate that the caller gives an app name, a config directory and an environment source ([REQ-CFG-0003](requirements.md)). `Loader::load` is the method `Loader::load::<T>()` of `Loader`, which returns `Result<T, ConfigError>` ([REQ-CFG-0003](requirements.md)). `Layers` is the stack type of the layered engine of `sc-config`, to which `Layers::push(source)` adds a source as the new highest layer ([REQ-CFG-0005](requirements.md)). [REQ-CFG-0001](requirements.md) is the record that covers the file layer of the `sc-config` crate (`crates/sc-config`) and decides the merge rules of `config/default.json` and `config/local.json`, which `Loader` runs on the layered engine without changing them. [REQ-CFG-0002](requirements.md) is the record that covers the environment layer of the `sc-config` crate (`crates/sc-config`) and decides the naming scheme, the value parsing and the path rules of environment-variable overrides, which `Loader` runs on the layered engine without changing them. [REQ-CFG-0003](requirements.md) is the record that covers the `Loader` type of the `sc-config` crate (`crates/sc-config`), in which `Loader::load` reads `default.json` and `local.json` from the given config directory and takes overrides from the given environment source. [REQ-CFG-0004](requirements.md) is the record that covers the public error enum `ConfigError` of the `sc-config` crate (`crates/sc-config`), which is the error type of `Loader::load` and whose variants name the file or variable at fault.

**MUST statements:**

- `Loader::load` MUST run on `Layers` ([REQ-CFG-0005](requirements.md)).
- `Loader::load` MUST behave as [REQ-CFG-0001](requirements.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0002](requirements.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0003](requirements.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0004](requirements.md) states.

### Rationale

Running `Loader` on the engine leaves one pipeline.

### Success Criteria

1. Every existing test in `crates/sc-config/tests` passes without edits.

---

## REQ-CFG-0009: New `ConfigError` variants

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `ConfigError` is the public error enum of the `sc-config` crate and the error type of `load` and of `Loader::load` ([REQ-CFG-0004](requirements.md)). The REQ-CFG-0004 variants are the variants of `ConfigError` that [REQ-CFG-0004](requirements.md) states. A new variant is one of the four variants `UnknownKey`, `SourceFailed`, `AmbiguousFile` and `UnsupportedFormat` that this record lists in addition to the REQ-CFG-0004 variants. `Source` is the type of the field `origin` of `SourceFailed`. The inventory is the error inventory in [ADR-CFG-0001](architecture.md), which holds the stable codes and the recovery steps ([REQ-CFG-0004](requirements.md)). A stable code is the code of one variant, for example `CFG.UNKNOWN_KEY`. The `Display` text is the text that the `std::fmt::Display` implementation of `ConfigError` gives for a variant ([REQ-CFG-0004](requirements.md)). `MissingDefault` is the REQ-CFG-0004 variant for failure 1. Failure 1 is the failure of [REQ-CFG-0004](requirements.md) in which a required file does not exist.

A consumer's `LayerSource` reports its own failure as `SourceFailed`.

**MUST statements:**

- `ConfigError` MUST be the only error type of the crate `sc-config`.
- `ConfigError` MUST be `#[non_exhaustive]`.
- `ConfigError` MUST have the variant `UnknownKey { path, key }`.
- `ConfigError` MUST have the variant `SourceFailed { origin: Source, message }`.
- `ConfigError` MUST have the variant `AmbiguousFile { paths }`.
- `ConfigError` MUST have the variant `UnsupportedFormat { path, extension, feature }`.
- The variant `UnknownKey` MUST have the stable code `CFG.UNKNOWN_KEY` in the inventory.
- The variant `SourceFailed` MUST have the stable code `CFG.SOURCE` in the inventory.
- The variant `AmbiguousFile` MUST have the stable code `CFG.AMBIGUOUS_FILE` in the inventory.
- The variant `UnsupportedFormat` MUST have the stable code `CFG.UNSUPPORTED_FORMAT` in the inventory.
- Each new variant MUST have a recovery step in the inventory.
- The `Display` text of each new variant MUST name the path, key or source that the variant carries.
- The crate `sc-config` MUST return `AmbiguousFile` as [REQ-CFG-0011](requirements.md), in the bullets on how `StandardLayers` looks for each stem and on the files that exist for a stem, states.
- The crate `sc-config` MUST return `UnsupportedFormat` as [REQ-CFG-0011](requirements.md), in the bullets on a path whose feature is not enabled, states.
- The REQ-CFG-0004 variants MUST stay unchanged.
- The fields of the REQ-CFG-0004 variants MUST stay unchanged.
- The crate `sc-config` MUST return `MissingDefault` for any absent required file ([REQ-CFG-0004](requirements.md) failure 1).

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `StandardLayers` is the stack builder of the crate `sc-config` that products use ([ADR-CFG-0005](architecture.md)). `Layers` is the stack of sources of the layered engine, with the methods `Layers::load::<T>()` and `Layers::resolve()` ([REQ-CFG-0005](requirements.md)). The stack is the `Layers` stack that `.load::<T>()` and `.resolve()` of `StandardLayers` build. `T` is the caller's type that the final value is deserialised into ([REQ-CFG-0005](requirements.md)). `LayerSource` is the public trait that every source implements ([REQ-CFG-0005](requirements.md)). A consumer source is the `source` argument of `.insert`. `Slot` is the enum whose variants name the standard slots. A standard slot is one variant of the enum `Slot`. Slot order is the order of the standard slots, lowest first. A slot method is one of the seven methods `.defaults(value)`, `.system()`, `.user()`, `.project()`, `.local()`, `.env(prefixes)` and `.flags(value)` of `StandardLayers`. `prefixes` is the consumer's list of literal env prefixes, one per product ([REQ-CFG-0006](requirements.md), the bullets on the prefix and the explicit environment of `EnvSource`). An alias maps one exact variable name to a key path ([REQ-CFG-0006](requirements.md)). An environment override is a variable that sets a key of the loaded value ([REQ-CFG-0002](requirements.md)). `StandardContext` is the type that names the folder and the files for `StandardLayers`. The context is the `StandardContext` given to `StandardLayers::new`. The context's environment is the `environment` argument of `StandardContext::new`. `AppName` is the validated application name type ([REQ-CFG-0001](requirements.md)). `family` is the first argument of `StandardContext::new` and `<family>` is its text in a path. `family.env_prefix()` is the environment variable prefix of the name `family`, which ends in `__` ([REQ-CFG-0002](requirements.md)). `products` is the second argument of `StandardContext::new`, a product is one entry of `products`, and `<product>` is its text in a file name. List order is the order of the entries of `prefixes` for prefixes and the order of the entries of `products` for files. The home variable is the variable that relocates the user folder. The system dir is the directory that `.with_system_dir(dir)` sets. The project root, written `<project_root>`, is the directory that `.with_project_root(dir)` sets. The system folder is the folder of the `System` slot. The user folder is the folder of the `User` slot. The project folder is the folder of the `Project` slot and of the `Local` slot. `<home>` is the first part of the path `<home>/.<family>/`. `<ext>` is the file extension of a config file ([REQ-CFG-0011](requirements.md)). A stem is a file name without `<ext>`, either `<product>` or `<product>.local` ([REQ-CFG-0011](requirements.md), the bullets on how `StandardLayers` looks for each stem and on the files that exist for a stem). A local file is a file named `<product>.local.<ext>`. `FileSource` is the built-in source that reads one file, and an optional `FileSource` returns `Ok(None)` for an absent file ([REQ-CFG-0006](requirements.md)). `FileSource::accepts` limits a file to the given key paths ([REQ-CFG-0006](requirements.md)). A tool is a product, as the example below names one.

This item covers `StandardLayers`, the stack products use
([ADR-CFG-0005](architecture.md)).

`StandardContext::new` names the folder and the files.

Family `sc-agent` gives the home variable name `SC_AGENT_HOME`.

There is no per-tool sub-folder: a tool's file is
`<project_root>/.<family>/<tool>.<ext>`, for example
`.sc/plan-anchor.yaml` with family `sc` and product `plan-anchor`.

`<product>` and `<product>.local` are different stems, so `settings.yaml`
beside `settings.local.json` is allowed.

**MUST statements:**

- The enum `Slot` MUST be public.
- The enum `Slot` MUST carry the attribute `#[non_exhaustive]`.
- The standard slots MUST be the variants `Defaults`, `System`, `User`, `Project`, `Local`, `Env` and `Flags` of the enum `Slot`.
- The standard slots MUST be ordered, lowest first, as `Defaults`, `System`, `User`, `Project`, `Local`, `Env`, `Flags`.
- `StandardLayers` MUST provide the constructor `StandardLayers::new(ctx: StandardContext)`.
- `StandardLayers` MUST provide the slot method `.defaults(value)` for the slot `Defaults`.
- `StandardLayers` MUST provide the slot method `.system()` for the slot `System`.
- `StandardLayers` MUST provide the slot method `.user()` for the slot `User`.
- `StandardLayers` MUST provide the slot method `.project()` for the slot `Project`.
- `StandardLayers` MUST provide the slot method `.local()` for the slot `Local`.
- `StandardLayers` MUST provide the slot method `.env(prefixes)` for the slot `Env`.
- `StandardLayers` MUST provide the slot method `.flags(value)` for the slot `Flags`.
- Each slot method MUST take `self`.
- Each slot method MUST return `Self`.
- The `Env` slot MUST apply the prefixes of `prefixes` in list order.
- A later prefix of `prefixes` MUST win over an earlier prefix of `prefixes`.
- The `Env` slot MUST apply aliases after all prefixes of `prefixes`.
- A later call of one slot method MUST replace the earlier call of the same slot method.
- `StandardLayers` MUST load the slots in slot order, whatever the order of the slot method calls.
- `.load::<T>()` of `StandardLayers` MUST build the stack.
- `.load::<T>()` of `StandardLayers` MUST return what `Layers` returns for the stack ([REQ-CFG-0005](requirements.md)).
- `.resolve()` of `StandardLayers` MUST build the stack.
- `.resolve()` of `StandardLayers` MUST return what `Layers` returns for the stack ([REQ-CFG-0005](requirements.md)).
- `.insert(above: Slot, source: impl LayerSource + 'static)` of `StandardLayers` MUST add the consumer source directly above the slot that `above` names.
- Several consumer sources inserted at one point MUST apply in call order.
- `StandardContext` MUST provide the constructor `StandardContext::new(family: AppName, products: Vec<AppName>, environment: Vec<(OsString, OsString)>)`.
- `.with_home(dir)` of `StandardContext` MUST set the user folder.
- `.with_system_dir(dir)` of `StandardContext` MUST set the system dir.
- `.with_project_root(dir)` of `StandardContext` MUST set the project root.
- `.with_home_var(name: impl Into<String>)` of `StandardContext` MUST set, verbatim, the name of the home variable.
- The default name of the home variable MUST be `family.env_prefix()` with the trailing `__` replaced by `_HOME`.
- The folder of the `System` slot MUST be the system dir.
- When `.with_home(dir)` is set, the user folder MUST be `dir` itself, with nothing appended.
- When `.with_home(dir)` is not set and the home variable is set and non-empty in the context's environment, the user folder MUST be the value of the home variable itself, with nothing appended.
- When `.with_home(dir)` is not set and the home variable is not set or is empty in the context's environment, the user folder MUST be `<home>/.<family>/`.
- On Windows, `<home>` in `<home>/.<family>/` MUST be the value of `USERPROFILE` from the context's environment.
- On a system other than Windows, `<home>` in `<home>/.<family>/` MUST be the value of `HOME` from the context's environment.
- The folder of the `Project` slot MUST be `<project_root>/.<family>/`.
- The folder of the `Local` slot MUST be `<project_root>/.<family>/`.
- A slot whose folder is not set MUST read nothing.
- In every folder, `StandardLayers` MUST read each product's `<product>.<ext>` in list order.
- In every folder, `StandardLayers` MUST read each product's `<product>.local.<ext>` in list order.
- In every folder, `StandardLayers` MUST read the `<product>.local.<ext>` files after the `<product>.<ext>` files.
- In every folder, a local file MUST win over a `<product>.<ext>` file.
- `StandardLayers` MUST choose `<ext>` per stem as [REQ-CFG-0011](requirements.md), in the bullets on how `StandardLayers` looks for each stem and on the files that exist for a stem, states.
- `StandardLayers` MUST treat `<product>` and `<product>.local` as different stems.
- In the project folder, the `<product>.<ext>` files MUST be the `Project` slot.
- In the project folder, the `<product>.local.<ext>` files MUST be the `Local` slot.
- In the system folder, the `<product>.<ext>` files and the `<product>.local.<ext>` files MUST both belong to the `System` slot.
- In the user folder, the `<product>.<ext>` files and the `<product>.local.<ext>` files MUST both belong to the `User` slot.
- `StandardLayers` MUST read every file as an optional `FileSource`.
- `.accepts(product, paths)` of `StandardLayers` MUST apply `FileSource::accepts` to the files of that product in every slot.
- `.accepts(product, paths)` of `StandardLayers` MUST ignore a product that is not in the context.
- `.alias(variable, path)` of `StandardLayers` MUST add an alias to the `Env` slot.
- A call of `.alias(variable, path)` MUST fill the `Env` slot even when `.env` is not called.

**MUST NOT statements:**

- `StandardLayers` MUST NOT load a slot whose slot method is not called, except that a call of `.alias(variable, path)` fills the `Env` slot.
- `StandardLayers` MUST NOT provide a way to reorder slots.
- `StandardLayers` MUST NOT apply the home variable as an environment override, whatever the env prefixes.
- `StandardLayers` MUST NOT use a per-tool sub-folder.

### Rationale

If each product picks its own order and paths, products built on
`sc-config` behave differently. One builder with fixed slots and
consumer-given names (family, products, env prefix, aliases) makes them
behave the same and keeps the folder layout `~/.<family>/<product>.<ext>`
that sc-agent uses. The owner ruled on 2026-11-28 that consumers move their
files into this layout, so there is no per-tool sub-folder.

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `FileSource` is the built-in source of `sc-config` that reads one file ([REQ-CFG-0006](requirements.md)). The path is the path given to `FileSource::new(path)`. `StandardLayers` is the stack products use ([REQ-CFG-0010](requirements.md)). A parser is `serde_json`, `serde-saphyr` or `toml`, as used to parse one file. A format is the file format of a file: JSON, YAML or TOML. The `yaml` feature and the `toml` feature are features of `sc-config` that a build can enable. The feature of the extensions `.yaml` and `.yml` is `yaml`, and the feature of the extension `.toml` is `toml`. An extension is not enabled when its feature is not enabled. The feature check is the check that finds a `.yaml`, `.yml` or `.toml` path whose feature is not enabled. The absent-file check is the check that finds that the file at the path does not exist ([REQ-CFG-0006](requirements.md)). `.optional()` is the `FileSource` method that makes an absent file return `Ok(None)` ([REQ-CFG-0006](requirements.md)). A stem is `<product>` or `<product>.local` ([REQ-CFG-0010](requirements.md), the bullets on the `<product>.<ext>` and `<product>.local.<ext>` files). A slot is one of the standard slots of `StandardLayers` ([REQ-CFG-0010](requirements.md)). `paths` is the field of `ConfigError::AmbiguousFile { paths }`. `Parse` is the error that non-UTF-8 content of a JSON file gives. `load` is the function of [REQ-CFG-0001](requirements.md) and `Loader` is the type that runs the rules of [REQ-CFG-0001](requirements.md) on the layered engine. Merge is the function `merge(base, overlay)` of [REQ-CFG-0001](requirements.md). `accepts` is the `FileSource` method that limits a file to given key paths ([REQ-CFG-0006](requirements.md)). Provenance is the report of the `Source` of each leaf of a layer ([REQ-CFG-0006](requirements.md)). Deserialisation is the step that turns the final value into the caller's type `T` ([REQ-CFG-0001](requirements.md)). The format table is the table of `sc-config` that names the formats. `FileSource` dispatch is the step in which `FileSource` picks the parser. The probe list is the list of extensions that `StandardLayers` looks for each stem with. The `UnsupportedFormat` text is the text of the error `ConfigError::UnsupportedFormat`.

This item covers how `FileSource` ([REQ-CFG-0006](requirements.md)) and
`StandardLayers` ([REQ-CFG-0010](requirements.md)) handle file formats.

The feature check comes before the absent-file check, so `.optional()` does
not hide it.

A file whose extension is not enabled is not looked for, so a default build
behaves exactly as before.

Other non-UTF-8 content in a YAML or TOML file is `Parse`, as for JSON.

`load` and `Loader` stay JSON-only.

`FileSource` dispatch, the probe list and the `UnsupportedFormat` text all
read the format table, so adding a format is a one-row change.

**MUST statements:**

- `FileSource` MUST pick the parser by the extension of the path.
- `FileSource` MUST compare the extension of the path ASCII case-insensitively.
- `FileSource` MUST use `serde_json` for a `.json` path.
- `FileSource` MUST use `serde-saphyr` for a `.yaml` path when the `yaml` feature is enabled.
- `FileSource` MUST use `serde-saphyr` for a `.yml` path when the `yaml` feature is enabled.
- `FileSource` MUST use `toml` for a `.toml` path when the `toml` feature is enabled.
- Every parser MUST produce one `serde_json::Value`.
- `FileSource` MUST return `ConfigError::UnsupportedFormat { path, extension, feature }` for a `.yaml`, `.yml` or `.toml` path whose feature is not enabled.
- The error `ConfigError::UnsupportedFormat { path, extension, feature }` MUST name the feature to enable.
- `FileSource` MUST make the feature check before the absent-file check.
- `FileSource` MUST read a path with any extension other than `.json`, `.yaml`, `.yml` and `.toml` as JSON.
- `FileSource` MUST read a path with no extension as JSON.
- `StandardLayers` MUST always look for each stem with the extension `.json`.
- `StandardLayers` MUST look for each stem with the extension `.yaml` when the `yaml` feature is enabled.
- `StandardLayers` MUST look for each stem with the extension `.yml` when the `yaml` feature is enabled.
- `StandardLayers` MUST look for each stem with the extension `.toml` when the `toml` feature is enabled.
- When no file exists for a stem, the slot MUST read nothing for that stem.
- When one file exists for a stem, `StandardLayers` MUST read that file.
- When two or more files exist for a stem in one folder, `StandardLayers` MUST return `ConfigError::AmbiguousFile { paths }`.
- When two or more files exist for a stem in one folder, the `paths` of the `ConfigError::AmbiguousFile { paths }` MUST list every path found.
- When two or more files exist for a stem in one folder, the `paths` of the `ConfigError::AmbiguousFile { paths }` MUST be in byte order.
- `FileSource` MUST accept a UTF-8 byte-order mark at the start of a YAML file.
- `FileSource` MUST accept a UTF-8 byte-order mark at the start of a TOML file.
- `FileSource` MUST return `Parse` for a YAML file whose content, apart from a UTF-8 byte-order mark at the start, is not UTF-8.
- `FileSource` MUST return `Parse` for a TOML file whose content, apart from a UTF-8 byte-order mark at the start, is not UTF-8.
- `load` MUST read `config/default.json` ([REQ-CFG-0001](requirements.md)) whatever features are enabled.
- `load` MUST read `config/local.json` ([REQ-CFG-0001](requirements.md)) whatever features are enabled.
- `Loader` MUST read `config/default.json` ([REQ-CFG-0001](requirements.md)) whatever features are enabled.
- `Loader` MUST read `config/local.json` ([REQ-CFG-0001](requirements.md)) whatever features are enabled.
- `sc-config` MUST have one internal format table.
- The format table MUST have one row per extension.
- Each row of the format table MUST hold the extension.
- Each row of the format table MUST hold the feature.
- Each row of the format table MUST hold the parser function returning `serde_json::Value`.
- The format table MUST be the only place a format is named.
- `FileSource` dispatch MUST read the format table.
- The probe list MUST read the format table.
- The `UnsupportedFormat` text MUST read the format table.
- `ConfigError::AmbiguousFile` MUST exist in every build, whatever features are enabled.
- `ConfigError::UnsupportedFormat` MUST exist in every build, whatever features are enabled.

**MUST NOT statements:**

- Merge MUST NOT see the format ([ADR-CFG-0002](architecture.md)).
- `accepts` MUST NOT see the format ([ADR-CFG-0002](architecture.md)).
- Provenance MUST NOT see the format ([ADR-CFG-0002](architecture.md)).
- Deserialisation MUST NOT see the format ([ADR-CFG-0002](architecture.md)).
- `StandardLayers` MUST NOT look for a file whose extension is not enabled.
- The format table MUST NOT be public.

### Rationale

Reading a path with an unknown extension as JSON (the bullets on reading
a path as JSON) breaks no existing caller: the only consumer outside this crate, sc-agent
(`crates/sc-agent/src/lib.rs`), passes `sc-agent.json`, `decidr.json` and
`decidr.local.json` (checked 2026-11-28 with `grep -rn "FileSource::new"`
over sc-runtime and sc-agent).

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

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: A content failure is a failure of a YAML or TOML file that this record states as `ConfigError::Parse`. `ConfigError::Parse` is the error that this record names for a content failure, written `Parse` in short. The parser is the parser that reads the YAML or TOML file. The library is the library that provides `serde_saphyr::Budget`. The default budget is the default budget of the library, which has limits. A merge key is the YAML key `<<`. Core-schema tags are the tags of the YAML 1.2 core schema. `serde_json::Value` is the type that this record tests a value of a YAML or TOML file against.

This item covers the content rules for YAML and TOML files.

The other limits of the library's default budget are, for example, its node, event and total-scalar-size limits; their values are the library's and are not part of this crate's contract.

TOML keys are always strings.

JSON is unchanged for a duplicate key: `serde_json` keeps the last value (criterion 6).

JSON is unchanged for nesting depth: `serde_json`'s own recursion limit of 128 applies, as today.

**MUST statements:**

- The `ConfigError::Parse` of a content failure MUST carry the file path.
- The `ConfigError::Parse` of a content failure MUST carry the line that the parser reports, counted from 1.
- The `ConfigError::Parse` of a content failure MUST carry the column that the parser reports, counted from 1.
- The `ConfigError::Parse` of a content failure MUST carry `0` for the line and column when the parser gives none.
- The `ConfigError::Parse` of a content failure MUST carry a message that names the rule.
- A YAML file MUST be read with the YAML 1.2 core schema.
- The YAML scalar `yes` MUST load as a string.
- The YAML scalar `no` MUST load as a string.
- The YAML scalar `on` MUST load as a string.
- The YAML scalar `off` MUST load as a string.
- Each capitalised form of the YAML scalars `yes`, `no`, `on` and `off` MUST load as a string.
- The YAML scalar `0123` MUST load as the integer `123`.
- The YAML scalar `~` MUST load as null.
- The YAML scalar `null` MUST load as null.
- A timestamp-looking YAML scalar MUST load as a string.
- A YAML file MUST hold exactly one document.
- An empty YAML file MUST give `ConfigError::Parse`.
- A YAML file with a second document MUST give `ConfigError::Parse`.
- YAML aliases MUST be allowed in a YAML file that has at most 64 alias uses.
- The limit of 64 alias uses per file MUST be set through `serde_saphyr::Budget`.
- A YAML file with more than 64 alias uses MUST give `ConfigError::Parse`.
- The other limits of the library's default budget MUST apply to a YAML file.
- A breach of any other limit of the library's default budget MUST be reported as `ConfigError::Parse`.
- A YAML merge key (`<<`) MUST give `ConfigError::Parse`.
- A YAML tag other than the core-schema tags MUST give `ConfigError::Parse`.
- A YAML mapping key that is not a string MUST give `ConfigError::Parse`.
- A duplicate key in one mapping or table of a YAML file MUST give `ConfigError::Parse`.
- A duplicate key in one mapping or table of a TOML file MUST give `ConfigError::Parse`.
- A value in a YAML or TOML file that `serde_json::Value` cannot hold MUST give `ConfigError::Parse`.
- A YAML or TOML `inf` MUST give `ConfigError::Parse`.
- A YAML or TOML `-inf` MUST give `ConfigError::Parse`.
- A YAML or TOML `nan` MUST give `ConfigError::Parse`.
- An integer outside `i64` and `u64` in a YAML or TOML file MUST give `ConfigError::Parse`.
- A TOML date MUST become its RFC 3339 string.
- A TOML time MUST become its RFC 3339 string.
- A TOML date-time MUST become its RFC 3339 string.
- A YAML file with a nesting depth above 64, counted after alias expansion, MUST give `ConfigError::Parse`.
- A TOML file with a nesting depth above 64 MUST give `ConfigError::Parse`.

### Rationale

YAML 1.1 typing silently turns `NO` into `false`. Aliases can expand a
small file into a very large value, so expansion is capped. Rejecting
values that `serde_json::Value` cannot hold keeps the one merged value
exact. The limits this item states are fixed numbers so tests and
consumers can rely on them; no consumer has asked to change them.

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
**Version:** 1.0.0  

### Requirement Statement

Definitions: `sc-config` is the crate whose code is under `crates/sc-config/src`, which is the code this item binds. `ConfigError` is the public typed error enum of `sc-config` ([REQ-CFG-0004](requirements.md)). `T` in `Result<T, ConfigError>` is the type of the value the caller receives when the call does not fail. A standard trait implementation is an implementation of a standard trait (`Display`, `Debug`, `std::error::Error`, `From`) on a public type of `sc-config`. Test code is code inside `#[cfg(test)]` modules and code under `crates/sc-config/tests/`. `Loader` is a type of `sc-config`. `Loader::new` is the operation of `sc-config` that stores a validated `AppName` plus the caller's directory and environment. `AppName` is a type of `sc-config`. `AppName::new` is an operation of `sc-config` that can fail.

This item binds all code under `crates/sc-config/src`.

The panic rule for the four library crates of this repository is owned by
[NFR-RUN-0009](../requirements.md). There is no allowance for a commented
exception. Test code is exempt. This item applies that rule to `sc-config` and
adds two crate-specific rules that are stricter than the repository rule and
are decided in this document: the rule on `assert!`, `assert_eq!` and
`assert_ne!`, and the rule on `std::env::vars()`.

In Rust, `Result<T, ConfigError>` is the discriminated union the design calls
for: the caller receives either the value or a typed error and must handle
both.

`std::env::vars()` panics on a variable that is not valid Unicode.

Implementations of standard traits on public types (`Display`, `Debug`,
`std::error::Error`, `From`) are not "public methods" for the rule that a
public function or public method that can fail returns
`Result<T, ConfigError>`.

Decided: Only an operation that can fail returns `Result<T, ConfigError>`.
`Loader::new` stores a validated `AppName` plus the caller's directory and
environment, so it returns `Loader`. `AppName::new` can fail and returns
`Result<AppName, ConfigError>`. [NFR-RUN-0009](../requirements.md) requires
`Result` of operations that can fail.

**MUST statements:**

- Every public function and public method of `sc-config` that can fail, other than a standard trait implementation, MUST return `Result<T, ConfigError>` ([REQ-CFG-0004](requirements.md)).
- Code reachable from a public function of `sc-config`, other than test code, MUST use `get`, pattern matching or iterators where that code accesses a slice, a string, a `Vec` or a `serde_json::Value`.
- Code reachable from a standard trait implementation, other than test code, MUST use `get`, pattern matching or iterators where that code accesses a slice, a string, a `Vec` or a `serde_json::Value`.
- Non-test code of `sc-config` MUST use `std::env::vars_os()` in place of `std::env::vars()`.
- `Loader::new` MUST return `Loader`.
- `AppName::new` MUST return `Result<AppName, ConfigError>`.

**MUST NOT statements:**

- A public function or method of `sc-config` MUST NOT return `Option` to signal failure.
- A public function or method of `sc-config` MUST NOT return a boxed or opaque error (`Box<dyn Error>`, `anyhow::Error`).
- A public function or method of `sc-config` MUST NOT report failure by printing or logging.
- A code path reachable from a public function or method of `sc-config` MUST NOT panic for any input, which covers any app name, any directory path, any file content and any environment content including variables that are not valid Unicode.
- A code path reachable from a standard trait implementation MUST NOT panic for any input, which covers any app name, any directory path, any file content and any environment content including variables that are not valid Unicode.
- Code reachable from a public function of `sc-config`, other than test code, MUST NOT use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or panicking `[]` indexing ([NFR-RUN-0009](../requirements.md)).
- Code reachable from a standard trait implementation, other than test code, MUST NOT use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, or panicking `[]` indexing ([NFR-RUN-0009](../requirements.md)).
- Code reachable from a public function of `sc-config`, other than test code, MUST NOT use `assert!`, `assert_eq!` or `assert_ne!`.
- Code reachable from a standard trait implementation, other than test code, MUST NOT use `assert!`, `assert_eq!` or `assert_ne!`.
- Non-test code of `sc-config` MUST NOT call `std::env::vars()`.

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

## NFR-CFG-0002: `sc-config` depends on `serde` and `serde_json`, plus two optional format crates

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: `sc-config` is the crate whose manifest is the file `crates/sc-config/Cargo.toml`. The manifest is the file `crates/sc-config/Cargo.toml`. `ConfigError` is a type of the crate `sc-config`. `serde`, `serde_json`, `serde-saphyr` and `toml` are third-party crates. `thiserror` and `anyhow` are crates. The `toml` entry is the entry named `toml` in the `[dependencies]` table. A target-specific dependency table is a `[target.*.dependencies]` table.

This item binds `crates/sc-config/Cargo.toml`. It is the owner of the list of
third-party crates `sc-config` may depend on. The edges between the crates of
this workspace, the forbidden edges, and the boundary manifest under
`boundaries/sc-config/` that encodes them are owned by
[REQ-RUN-0005](../requirements.md), which refers to this item for the
third-party list.

The forbidden edges of `sc-config` are `sc-observability`,
`sc-observability-otlp` (the OTel export crate of `sc-observability`),
`tokio`, `sc-transport`, `sc-command` and `sc-runtime`. The obligation,
and the `forbidden_edges` entries of the boundary manifest that
`sc-lint-boundary` checks, are stated in
[REQ-RUN-0005](../requirements.md). This item adds only the `cargo tree`
check in criterion 3.

Decided: `[dev-dependencies]` is empty. Tests create a private directory
under `std::env::temp_dir` and remove it when the test ends. No third test
crate is added.

**MUST statements:**

- The `[dependencies]` table of the manifest MUST contain exactly the four entries `serde`, `serde_json`, `serde-saphyr` and `toml`.
- The `serde-saphyr` entry of the `[dependencies]` table of the manifest MUST set `optional = true`.
- The `serde-saphyr` entry of the `[dependencies]` table of the manifest MUST set `default-features = false`.
- The `serde-saphyr` entry of the `[dependencies]` table of the manifest MUST set features `["deserialize"]`.
- The `toml` entry of the `[dependencies]` table of the manifest MUST set `optional = true`.
- The `[features]` table of the manifest MUST contain exactly the three entries `default`, `yaml` and `toml`.
- The `[features]` table of the manifest MUST set `default = []`.
- The `[features]` table of the manifest MUST set `yaml = ["dep:serde-saphyr"]`.
- The `[features]` table of the manifest MUST set `toml = ["dep:toml"]`.
- The `ConfigError` type MUST be written by hand.
- The `[dev-dependencies]` table of the manifest MUST be empty.

**MUST NOT statements:**

- The crate `thiserror` MUST NOT be added as a dependency of `sc-config`.
- The crate `anyhow` MUST NOT be added as a dependency of `sc-config`.
- The manifest MUST NOT contain any optional dependency other than `serde-saphyr` and `toml`.
- The manifest MUST NOT contain any target-specific dependency table.

### Rationale

The design lists exactly `serde` and `serde_json` as the dependencies of
`sc-config` and states that `sc-observability` and its OTel export crate stay
independent of `sc-config`.
`sc-config` is the first thing a program calls and is linked into every CLI as
well as every daemon. A configuration crate that pulled in an async runtime or
a logging stack would add compile time and binary size to every small tool
that only wants to read a JSON file, and would make initialisation order
circular: logging is configured from the values this crate loads. The two
format crates are optional, so a default build still has only `serde` and
`serde_json`. Cargo unifies features across one build, so when one crate in
a build enables `yaml` or `toml`, every crate in that build that uses
`sc-config` gets that parser. Only parser code is added; no runtime, thread
or I/O changes.

### Success Criteria

1. Inspection of `crates/sc-config/Cargo.toml`: the `[dependencies]` table has
   the keys `serde`, `serde_json`, `serde-saphyr` and `toml` and no others,
   `serde-saphyr` and `toml` are optional, and the file has no
   `[target.*.dependencies]` table.
2. `cargo tree -p sc-config -e normal --depth 1`, run with default features,
   lists `serde` and `serde_json` as the only direct dependencies.
3. `cargo tree -p sc-config -e normal --prefix none`, run once without and
   once with `--all-features`, prints no line beginning with `<name> ` (the
   crate name followed by a space) for each of these names:
   `sc-observability`, `sc-observability-otlp`, `tokio`, `sc-transport`,
   `sc-command`, `sc-runtime`, `thiserror`, `anyhow`. The second run shows
   that no forbidden name arrives through the format crates' own
   dependencies. The match is on the start of the line because the first
   line of the output holds the checkout path, which may itself contain
   `sc-runtime`.
4. The boundary manifest under `boundaries/sc-config/` and the
   `sc-lint-boundary` run are checked by the criteria of
   [REQ-RUN-0005](../requirements.md).
5. `cargo tree -p sc-config -e normal --depth 1 --all-features` lists
   `serde`, `serde_json`, `serde-saphyr` and `toml` as the only direct
   dependencies.

---

## NFR-CFG-0003: `sc-config` API is synchronous in v0.1

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

Definitions: In this item, the crate `sc-config` is the code under `crates/sc-config/src`, which is the code this item binds. v0.1 is the first release of the crate `sc-config`.

This item binds all code under `crates/sc-config/src` for the first release
(v0.1).

A call to `load` or `Loader::load` reads the files, applies the overrides,
deserialises, and returns on the calling thread.

Automatic reloading, change notification and async interop are out of
scope for v0.1. If they are built later they SHOULD go into a separate
crate, possibly named `sc-config-tokio`, that depends on `sc-config`.

**MUST statements:**

- In v0.1, every public function of the crate `sc-config` MUST be synchronous.
- In v0.1, every public method of the crate `sc-config` MUST be synchronous.

**MUST NOT statements:**

- In v0.1, the crate `sc-config` MUST NOT contain an `async fn`.
- In v0.1, the crate `sc-config` MUST NOT contain an `.await`.
- In v0.1, the crate `sc-config` MUST NOT contain a public function that returns a `Future`.
- In v0.1, the crate `sc-config` MUST NOT watch files for changes.
- In v0.1, the crate `sc-config` MUST NOT reload configuration after a load has returned.
- In v0.1, the crate `sc-config` MUST NOT offer change notification, whether by callbacks, channels or subscriptions.
- In v0.1, the crate `sc-config` MUST NOT spawn threads.
- In v0.1, the crate `sc-config` MUST NOT spawn tasks.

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
