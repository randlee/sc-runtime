# `sc-config` Requirements

**ID Range:** REQ-CFG-0001 through REQ-CFG-0045; NFR-CFG-0001 through NFR-CFG-0008
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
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
| REQ-CFG-0013 through REQ-CFG-0016, REQ-CFG-0018 | Requirements: writing a config file (GitHub #419) | Active |
| REQ-CFG-0017 | Withdrawn 2026-12-10, never active; moved to REQ-CFGPY-0003 | Withdrawn |
| REQ-CFG-0019 through REQ-CFG-0020 | Requirements: split from REQ-CFG-0009 | Active |
| REQ-CFG-0021 through REQ-CFG-0023 | Requirements: split from REQ-CFG-0004 (phase-m) | Active |
| REQ-CFG-0024 through REQ-CFG-0025 | Requirements: split from REQ-CFG-0001 (phase-m, D25) | Active |
| REQ-CFG-0026 through REQ-CFG-0028 | Requirements: split from REQ-CFG-0002 (phase-m, D25) | Active |
| REQ-CFG-0029 through REQ-CFG-0032 | Requirements: split from REQ-CFG-0003 (phase-m, D32) | Active |
| REQ-CFG-0033 through REQ-CFG-0035 | Requirements: split from REQ-CFG-0005 (phase-m, D32) | Active |
| REQ-CFG-0036 through REQ-CFG-0037 | Requirements: split from REQ-CFG-0006 (phase-m, D32) | Active |
| REQ-CFG-0038 through REQ-CFG-0040 | Requirements: split from REQ-CFG-0010 (phase-m, D36) | Active |
| REQ-CFG-0041 | Requirements: split from REQ-CFG-0007 (phase-m, D36) | Active |
| REQ-CFG-0042 through REQ-CFG-0045 | Requirements: split from REQ-CFG-0011 (phase-m, D36) | Active |
| NFR-CFG-0001 through NFR-CFG-0008 | Non-functional requirements | Active |

---

## REQ-CFG-0001: `load` reads `default.json` and `local.json`

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D25): the merge rules moved to
[REQ-CFG-0024](requirements.md), and the `load` signature, the single
deserialisation, the role of the app name and the read-only rule moved to
[REQ-CFG-0025](requirements.md). An absent `local.json` is owned by
[REQ-CFG-0021](requirements.md). The design fixes the two file names and that
`local.json` is gitignored. `load` runs on the layered engine
([REQ-CFG-0008](requirements.md)).

**MUST statements:**

- `load` MUST read `config/default.json`, resolved against the process's current working directory.
- When `config/default.json` does not exist, `load` MUST return the `ConfigError` variant for a missing default file.
- When `config/local.json` exists, `load` MUST read it from the same directory as `config/default.json`.
- `load` MUST parse each file it reads as one JSON document.

### Rationale

`config/default.json` is checked in and documents every setting, so a load
without it has nothing to stand on. `config/local.json` is gitignored and
holds one machine's differences. The failure variants are listed in
[REQ-CFG-0004](requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test with only `default.json` present asserts the load succeeds and the result equals the content of `default.json`.
- [ ] A unit test with no `default.json` in the directory asserts `Err` with the missing-default-file variant.
- [ ] A unit test with `default.json` `{"a":1}` and `local.json` `{"a":2}` asserts the result is `{"a":2}`, showing `local.json` was read.
- [ ] A unit test with `default.json` content `{"a":1}{"b":2}` asserts `Err` with the parse-failure variant.

---

## REQ-CFG-0024: `load` merges `local.json` over `default.json`, then applies overrides

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0001](requirements.md) (owner, phase-m,
decision D25); the merge table and the worked example moved unchanged. This
record also owns the precedence of overrides over both files, which
[REQ-CFG-0002](requirements.md) item 14 stated before its split.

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

**MUST statements:**

- `load` MUST merge the `local.json` value over the `default.json` value with the `merge(base, overlay)` table above.
- An environment override MUST take precedence over the value of the same key in `config/default.json` and in `config/local.json`.

### Rationale

Recursive object merge lets `local.json` change one nested key without
restating its siblings, so a developer's local file stays a few lines long.
Replacing arrays whole avoids the question of how two lists combine, which has
no answer that suits every setting. Overrides come last so a deployment or CI
can change a setting without editing a file ([REQ-CFG-0002](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test writes the `default.json` and `local.json` of the worked example into a temporary directory, loads with an empty environment into `serde_json::Value`, and asserts the result equals the merged value shown above.
- [ ] A unit test with `default.json` `{"a":[1,2,3]}` and `local.json` `{"a":[9]}` asserts the result is `{"a":[9]}`.
- [ ] A unit test with `default.json` `{"a":{"b":1,"c":2}}` and `local.json` `{"a":{"b":null}}` asserts the result is `{"a":{"b":null,"c":2}}`.
- [ ] A unit test with `default.json` `{"a":1}` and `local.json` `{"a":{"b":2}}` asserts the result is `{"a":{"b":2}}`.
- [ ] A unit test with `default.json` `{"a":1}`, `local.json` `{"a":2}` and an environment override that sets `a` to `3` asserts the result is `{"a":3}`.

---

## REQ-CFG-0025: `load` signature, one deserialisation, and no file writes

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0001](requirements.md) (owner, phase-m,
decision D25).

`app` is an `sc_config::AppName`. Callers construct it with `AppName::new` or
`TryFrom<&str>`; a rejected name fails there with `ConfigError::InvalidName`
and code `CONFIG.INVALID_NAME` (decision D13) and does not reach `load`.

**MUST statements:**

- `sc-config` MUST export `pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>`.
- `load` MUST deserialise the final value into `T` exactly once, with `serde_json::from_value::<T>`.

**MUST NOT statements:**

- The `app` argument MUST NOT change which files `load` reads.
- `load` MUST NOT write to the file system.

### Rationale

Deserialising once, after every layer is applied, means a field set only by an
override still type-checks against `T`. The app name selects only the
environment-variable prefix ([REQ-CFG-0002](requirements.md)), so two apps
sharing a config directory read the same files. A loader that writes would
surprise a user who runs it in a checked-in directory.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile test calls `sc_config::load::<serde_json::Value>(AppName::new("my-app")?)`.
- [ ] A unit test lists the temporary config directory before and after a load and asserts the file names and file contents are unchanged.
- [ ] A unit test loads one temporary config directory twice with an empty environment, once for app `my-app` and once for app `other-app`, and asserts the two results are equal.
- [ ] Inspection: the `load` path calls `serde_json::from_value` once.

---

## REQ-CFG-0002: Environment override names start with the app prefix

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D25): the key path moved to
[REQ-CFG-0026](requirements.md), value parsing to
[REQ-CFG-0027](requirements.md), applying an override to
[REQ-CFG-0028](requirements.md), and precedence over the files to
[REQ-CFG-0024](requirements.md). The design fixes only that JSON config
files have environment-variable overrides; the naming scheme is decided in
this document. `load` runs these rules on the layered engine
([REQ-CFG-0008](requirements.md)).

An application name is `sc_config::AppName`. `AppName::new` accepts only ASCII
`A-Z`, `a-z`, `0-9`, `-`, and `_`, length 1 through 64 bytes; every other
string is `ConfigError::InvalidName` with code `CONFIG.INVALID_NAME` (amended
2026-12-27, owner, phase-m, decision D13). The only accept and reject list is
`tests/fixtures/app-name-vectors.json`.

Decided: Matching variables are applied in ascending order of the variable
name's encoded bytes; process-environment order is not used. A variable whose
name starts with the prefix and whose name or value is not valid Unicode
returns `ConfigError::NonUnicode` (code `CFG.NON_UNICODE`); a non-Unicode name
without the prefix is ignored.

**MUST statements:**

- The override prefix MUST be the app name with every ASCII lower-case letter upper-cased and every `-` replaced by `_`, followed by `__`.
- `load` MUST treat a variable as an override when its name starts with the override prefix, compared exactly and case-sensitively.

**MUST NOT statements:**

- `load` MUST NOT apply a variable whose name does not start with the override prefix.

### Rationale

Deployments and CI need to change a setting without editing a file. A prefix
per app keeps one app's variables from reaching another; `my-app` and
`my_app` share `MY_APP__`. `AppName::env_prefix` implements the prefix rule.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test asserts `AppName::new("my-app")?.env_prefix()` and `AppName::new("my_app")?.env_prefix()` both equal `MY_APP__`.
- [ ] A unit test with file value `{"daemon":{"port":1}}` and only `OTHER_APP__DAEMON__PORT=2`, `MY_APP_DAEMON_PORT=3` and `my_app__daemon__port=4` set asserts that the result for app `my-app` is `{"daemon":{"port":1}}`.
- [ ] A unit test for app `my-app` with `MY_APP__A=1` asserts the result has `a` equal to `1`.

---

## REQ-CFG-0026: An override name after the prefix is a `__`-separated key path

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0002](requirements.md) items 4 to 7 (owner,
phase-m, decision D25). A single `_` is part of a key, not a separator. A key
that contains an ASCII upper-case letter or `__` cannot be addressed, and an
array is overridden whole. An empty segment is the cannot-be-applied failure
(`ConfigError::Override`, code `CFG.OVERRIDE`): `MY_APP__`, `MY_APP__A____B`
and `MY_APP__A__` each return it.

**MUST statements:**

- `load` MUST split the part of an override name after the override prefix at every non-overlapping `__`, scanning left to right.
- `load` MUST use the segments, converted to ASCII lower case and kept in order, as the key path.

### Rationale

`__` is the separator so that a key may itself contain `_`, which snake-case
keys do. Lower-casing lets variables follow the upper-case convention while
JSON keys stay snake case.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test with file value `{}` and `MY_APP__DAEMON__MAX_CONNECTIONS=5` asserts the result is `{"daemon":{"max_connections":5}}`.
- [ ] A unit test with `MY_APP__A____B=1` asserts `Err` with `ConfigError::Override` naming that variable.

---

## REQ-CFG-0027: An override value is parsed as JSON, else kept as a string

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0002](requirements.md) items 8 to 10 (owner,
phase-m, decision D25). `8080` is a number, `true` a boolean, `null` JSON
null, `["a"]` an array, `{"x":1}` an object and `"8080"` (with the quotes)
the string `8080`; `debug` becomes `"debug"` and the empty value `""`.

**MUST statements:**

- When `serde_json::from_str::<serde_json::Value>` parses an override value, `load` MUST use the parsed JSON value.
- When that parse fails, `load` MUST use the override value unchanged as a JSON string.

### Rationale

Parsing as JSON lets a number or a boolean be overridden with the right type,
so a `u16` port field still deserialises; falling back to a string keeps paths
and log levels free of quoting.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test asserts, one case each, that the values `8080`, `true`, `null`, `["a"]` and `{"x":1}` produce a JSON number, boolean, null, array and object at the addressed key.
- [ ] A unit test asserts that `debug`, `0.0.0.0`, the empty value and `"8080"` (with quotes) produce `"debug"`, `"0.0.0.0"`, `""` and `"8080"`.
- [ ] A unit test deserialises into a struct with `port: u16` inside `daemon`, with `MY_APP__DAEMON__PORT=8080`, and asserts `port == 8080`.

---

## REQ-CFG-0028: Applying an override creates missing objects and fails on a non-object

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0002](requirements.md) items 11 to 13 (owner,
phase-m, decision D25). For a key path `k1, ..., kn` the walk starts at the
document root and visits `k1` to `k(n-1)`.

**MUST statements:**

- When the current object of the walk lacks the next key, `load` MUST create an empty object at that key.
- When a value on the walk, including the root, is not a JSON object, `load` MUST return the `ConfigError` variant for an override that cannot be applied.
- At the last object, `load` MUST replace the value at `kn` whole with the override value.

### Rationale

Failing on a path that runs through a non-object surfaces a typo or a stale
variable instead of reshaping the document behind the user's back. An object
override replaces rather than merges, so the result is what the variable says.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test with file value `{}` and `MY_APP__A__B__C=1` asserts the result is `{"a":{"b":{"c":1}}}`.
- [ ] A unit test with file value `{"daemon":{"port":7400}}` and `MY_APP__DAEMON__PORT__X=1` asserts `Err` with the cannot-be-applied variant naming `MY_APP__DAEMON__PORT__X`.
- [ ] A unit test with file value `{"daemon":{"host":"h","port":1}}` and `MY_APP__DAEMON={"port":2}` asserts the result is `{"daemon":{"port":2}}`.

---

## REQ-CFG-0003: An explicit `Layers` stack takes caller-supplied file and environment sources

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32): the exports moved to
[REQ-CFG-0029](requirements.md), the supplied-sources-only rule and the shared
rules to [REQ-CFG-0030](requirements.md), the free function `load` and
`std::env::vars_os` to [REQ-CFG-0031](requirements.md), and the test-state and
literal-path rules to [REQ-CFG-0032](requirements.md). This record keeps the
construction of an explicit `Layers` stack.

`Layers::new()` returns an empty stack. `Layers::push(source)` adds a source
and returns the stack. Neither constructor returns `Result`. Environment pairs
are `OsString` so a non-Unicode value is reported instead of panicking; the
pairs may be built in memory as a `Vec`. `AppName` selects the environment
prefix through `app.env_prefix()`.

**MUST statements:**

- A caller MUST be able to build a `Layers` stack from an explicit config directory and an explicit environment source.
- An `EnvSource` MUST hold only the (variable name, value) pairs its caller supplies.
- `Layers` MUST expose `Layers::load::<T>()` for any `T: serde::de::DeserializeOwned`, returning `Result<T, ConfigError>`.
- `Layers` MUST be able to express the `load` preset as the ordered stack: required `FileSource::new(config_dir.join("default.json"))`, `FileSource::new(config_dir.join("local.json")).optional()`, then `EnvSource::new(app.env_prefix(), environment)`.

### Rationale

The process environment and the current working directory are global to the
process. Passing the directory and the environment in explicitly lets this
crate's tests and the tests of any program that uses it run in parallel with
their own temporary directories ([NFR-RUN-0005](../requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test creates two temporary directories with different `default.json` content, builds one explicit `Layers` stack per directory, and asserts each returns its own directory's values.
- [ ] A unit test passes an in-memory environment containing `MY_APP__A=1` to `EnvSource::new("MY_APP__", environment)` in a `Layers` stack over file value `{"a":0}`, without setting any process variable, and asserts the result is `{"a":1}`.
- [ ] A unit test passes an empty in-memory environment and asserts the result equals the file value.
- [ ] A compile test calls `Layers::new().push(source).load::<serde_json::Value>()` and binds the result to `Result<serde_json::Value, ConfigError>`.

---

## REQ-CFG-0029: `sc-config` exports the explicit-composition types

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0003](requirements.md) item 1.

**MUST statements:**

- `sc-config` MUST export the types `Layers`, `FileSource`, `EnvSource` and `AppName` at the crate root.

### Rationale

A caller that composes its own stack needs these four names from the crate root.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection: `crates/sc-config/src/lib.rs` exports `AppName`, `Layers`, `FileSource` and `EnvSource`.
- [ ] A compile test outside the crate names `sc_config::Layers`, `sc_config::FileSource`, `sc_config::EnvSource` and `sc_config::AppName`.

---

## REQ-CFG-0030: An explicit `Layers` stack reads only its supplied sources

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0003](requirements.md) items 6 and 7. The explicit stack is the one [REQ-CFG-0003](requirements.md) describes.

**MUST statements:**

- An explicit `Layers` stack MUST read only the file paths and environment pairs its caller supplies.
- An explicit `Layers` stack MUST apply the file merge of [REQ-CFG-0024](requirements.md) and the override rules of [REQ-CFG-0026](requirements.md) through [REQ-CFG-0028](requirements.md), as the free function `load` does.

### Rationale

A stack that read the process environment would make tests race on global state; one set of merge and override rules keeps the explicit stack and `load` interchangeable.

### Success Criteria

**Acceptance Criteria:**

- [ ] An integration test starts a helper executable with `std::process::Command` and `.env("MY_APP__A", "1")`. The helper builds an explicit `Layers` stack for app `my-app` over a directory whose `default.json` is `{"a":0}`, with an empty in-memory environment, and prints the result. The test asserts the printed value is `{"a":0}`.
- [ ] A unit test runs the merge and override cases of the REQ-CFG-0024 and REQ-CFG-0026 through REQ-CFG-0028 criteria through an explicit stack and asserts the same results.

---

## REQ-CFG-0031: The free function `load` is the explicit stack over `./config` and the process environment

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0003](requirements.md) items 8 and 9. Using `./config` and the process environment as the
defaults of `load` is decided in this document; the design fixes only the file
names `config/default.json` and `config/local.json`.

**MUST statements:**

- `load::<T>(app)` MUST return the same result as the stack of [REQ-CFG-0003](requirements.md) with app name `app`, the directory `config` resolved against the current working directory, and the process environment.
- When `load` reads the process environment, it MUST read it with `std::env::vars_os`.

**MUST NOT statements:**

- `sc-config` MUST NOT call `std::env::vars`.

### Rationale

`std::env::vars` panics when any variable is not valid Unicode; `vars_os` lets a non-Unicode value be reported as an error.

### Success Criteria

**Acceptance Criteria:**

- [ ] An integration test writes `config/default.json` with content `{"a":0}` under a temporary directory `D`, starts a helper executable with `.current_dir(D)` and `.env("MY_APP__A", "1")` that calls `sc_config::load::<serde_json::Value>` for `AppName::new("my-app")` and prints the result, and asserts the printed value is `{"a":1}`.
- [ ] `grep -rn "env::vars()" crates/sc-config/src` returns no match.

---

## REQ-CFG-0032: `sc-config` code and tests leave process state and literal paths alone

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0003](requirements.md) items 10 and 11. Setting the environment or working directory of a
child process with `std::process::Command::env` and
`std::process::Command::current_dir` is allowed, because it does not change
the state of the test process. The process-changing calls are
`std::env::set_var`, `std::env::remove_var` and `std::env::set_current_dir`.
The repository-wide rule is
[NFR-RUN-0005](../requirements.md); extending the literal-path ban to this
crate's test code is decided in this document.

**MUST statements:**

- Each test of `sc-config` that needs a directory MUST obtain it from a temporary-directory API.

**MUST NOT statements:**

- Code under `crates/sc-config`, in `src/` or in tests, MUST NOT change the environment variables of its own process.
- Code under `crates/sc-config`, in `src/` or in tests, MUST NOT change the working directory of its own process.
- A file under `crates/sc-config` MUST NOT contain the literal path prefix `/tmp/`, `/home/` or `/Users/`.

### Rationale

A test that sets a variable or changes directory races with every other test in the same binary, and Rust's test runner runs tests in parallel by default.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rnE "set_var|remove_var|set_current_dir" crates/sc-config` returns no match.
- [ ] `grep -rnE "/tmp/|/home/|/Users/" crates/sc-config` returns no match.
- [ ] `cargo test -p sc-config` passes with the default parallel test runner, and passes when two such commands run at the same time.

---

## REQ-CFG-0004: `ConfigError` variants name the file or variable at fault

**Status:** Active  
**Version:** 3.2.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, decision D24): the one-variant-per-failure statement is removed; REQ-CFG-0009 owns it.

Amended 2026-12-27 (owner, phase-m, decision D13): the name-rejection code is
`CONFIG.INVALID_NAME`; `APP.INVALID_NAME` stays with `sc-transport`.

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `ConfigError` is
generated by `sc_error::error_codes!`, whose variants hold plain values only.
The underlying `std::io::Error` of failure 2 becomes the `sc_error::Error`
source, and the file and variable lists of failure 5 become the error's
details.

This item covers the public error enum `ConfigError` of the `sc-config` crate
(`crates/sc-config`). It is the error type of `load` and of `Layers::load`.
The variants added to it, and its `#[non_exhaustive]` attribute, are stated in
[REQ-CFG-0009](requirements.md).

Split 2026-12-27 (ruling pyr, phase-m): the `local.json` handling moved to
[REQ-CFG-0021](requirements.md), the `Display` text to
[REQ-CFG-0022](requirements.md) and the trait implementations to
[REQ-CFG-0023](requirements.md). Failure 5 lists contributing files and
variables because the type mismatch is found in the merged document, where
the origin of a value is no longer known.

| # | Failure | Data the variant MUST carry |
|---|---|---|
| 1 | a required file does not exist; for the `load` preset the required file is `default.json` in the config directory | the full path that was looked for |
| 2 | `default.json` or `local.json` exists but cannot be read (for example permission denied, or the path is a directory) | the file path |
| 3 | a file's content is not valid in the format its `FileSource` parses ([REQ-CFG-0011](requirements.md)); this includes content that is not valid UTF-8 | the file path, and the line and column reported by the parser of that format; for JSON these are `serde_json::Error::line()` and `column()` |
| 4 | an environment override cannot be applied because its key path passes through a value that is not a JSON object | the full environment variable name |
| 5 | the merged document does not deserialise into the caller's type `T` | the message of the `serde_json::Error`, the paths of the files that were read, and the names of the environment variables that were applied |

Decided: The five load failures are `MissingDefault { path }`,
`Read { path }` with the `std::io::Error` as the error's source,
`Parse { path, line, column, message }`, `Override { variable }`, and
`Deserialize { message }` with `files` and `variables` in the details. Name construction adds
`InvalidName { name }` with code `CONFIG.INVALID_NAME`. A prefix-matching
non-Unicode environment entry adds `NonUnicode { variable }`. Stable codes
and recovery steps are the error inventory in
[ADR-CFG-0001](architecture.md).

One distinct variant per failure in the table above is required by
[REQ-CFG-0009](requirements.md) statement 3 (decision D24).

**MUST statements:**

- Each `ConfigError` variant MUST carry the data its table row lists as typed fields, or for a list in the error's details, and not only inside a message string.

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

All tests live in `crates/sc-config` and use explicit `Layers` sources with a temporary
directory and an in-memory environment.

1. A test with an empty config directory asserts `Err` with the failure 1
   variant and that the carried path ends with `default.json`.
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

---

## REQ-CFG-0021: A missing `local.json` is not an error; an unreadable one is

**Status:** Active  
**Version:** 1.0.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0004](requirements.md) (ruling pyr, phase-m). Failure numbers are the rows of the table in REQ-CFG-0004. The error of failure 2 should have the underlying `std::io::Error` as its source.

**MUST NOT statements:**

- A missing `local.json` MUST NOT produce an error.

**MUST statements:**

- A `local.json` that exists but cannot be read MUST produce failure 2.
- A required file that is not found MUST produce failure 1.
- Every I/O error on a config file other than a required file not found MUST produce failure 2.

### Rationale

`local.json` is an optional per-machine override, so its absence is normal; skipping one that exists but cannot be read would silently drop the user's overrides.

### Success Criteria

1. A test with no `local.json` and a valid `default.json` asserts `Ok`.
2. A test in which `default.json` is a directory (not a file) asserts `Err` with the failure 2 variant carrying that path.
3. A test in which `local.json` is a directory asserts `Err` with the failure 2 variant carrying the `local.json` path.

---

## REQ-CFG-0022: `ConfigError` text names the file or variable at fault

**Status:** Active  
**Version:** 1.1.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0004](requirements.md) (ruling pyr, phase-m). Failure numbers are the rows of the table in REQ-CFG-0004.

Amended 2026-12-27 (owner, phase-m, decision D35): variants that keep lists in the error's details (decision D2), namely `Deserialize` and `AmbiguousFile`, render those lists in their `Display` text.

**MUST statements:**

- The `Display` text of every `ConfigError` variant MUST contain the file path or the variable name that the variant carries as a field.
- The `Display` text of the `Deserialize` and `AmbiguousFile` variants MUST contain the lists that the error's details hold.
- The `Display` text of failure 3 MUST contain the line and the column.

### Rationale

In a generated project `main.rs` prints this error to the terminal before any logging exists; text that names the file, position or variable turns the message into a fix.

### Success Criteria

1. For each of the five errors produced by the tests of REQ-CFG-0004, a test asserts that `to_string()` contains the carried file path or variable name, and for failure 3 the line number.
2. A test asserts that the `to_string()` of the failure 5 error contains each file path and variable name in its details, and that the `to_string()` of an `AmbiguousFile` error contains each matching path.

---

## REQ-CFG-0023: `ConfigError` implements the standard error traits

**Status:** Active  
**Version:** 1.0.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Split 2026-12-27 from [REQ-CFG-0004](requirements.md) (ruling pyr, phase-m). 

**MUST statements:**

- `ConfigError` MUST implement `std::fmt::Debug`.
- `ConfigError` MUST implement `std::fmt::Display`.
- `sc_error::Error` MUST implement `std::error::Error`, which requires `std::fmt::Debug` and `std::fmt::Display`.

### Rationale

A caller prints the error and passes it on through `?`, which needs the standard traits.

### Success Criteria

1. A compile-time test asserts `ConfigError: std::fmt::Debug + std::fmt::Display` and `sc_error::Error: std::error::Error`.

---

## REQ-CFG-0005: `LayerSource` is the public extension trait of the layered engine

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32): the call order of
`resolve` moved to [REQ-CFG-0033](requirements.md), the fold and failure lists
to [REQ-CFG-0034](requirements.md), and the single deserialisation to
[REQ-CFG-0035](requirements.md). `load` ([REQ-CFG-0008](requirements.md)) and
`StandardLayers` ([REQ-CFG-0010](requirements.md)) are stacks built on
`Layers`; the crate has no other load pipeline ([ADR-CFG-0004](architecture.md)).

```rust
pub trait LayerSource {
    fn load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>;
}
```

`base` is the value accumulated from the layers below, read-only. `Ok(None)`
means the source is absent and contributes nothing. `Layer::new(source:
Source, value)` builds a layer; `source` is what provenance reports for its
leaves ([REQ-CFG-0007](requirements.md)). A key path is a list of string
segments. `Layers::new()` creates an empty stack and `Layers::push(source)`
adds a source as the new highest layer; precedence is push order.

**MUST statements:**

- `sc-config` MUST export the public trait `LayerSource` with exactly the method shown above.
- `LayerSource` MUST be object-safe.
- A type defined outside `sc-config` MUST be able to implement `LayerSource`.

### Rationale

PR #153 added a second loader with its own file checks, environment order
and a fixed precedence. One engine over caller-supplied sources removes the
fork, and the public trait is the extension point: a consumer that needs a
keychain, a remote store or another file format writes a source.

### Success Criteria

**Acceptance Criteria:**

- [ ] A source defined in a test file under `crates/sc-config/tests` implements `LayerSource`, and its value appears in the result.
- [ ] A test holds sources as `Box<dyn LayerSource>` in one stack and loads it.

---

## REQ-CFG-0033: `Layers::resolve` calls each source once, lowest first

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0005](requirements.md) item 4.

**MUST statements:**

- `Layers::resolve()` MUST call the `load` method of each source once, lowest layer first.
- `Layers::resolve()` MUST pass each source's `load` the value accumulated from the layers below that source.
- When a source returns `Ok(None)`, `Layers::resolve()` MUST leave the accumulated value unchanged.
- When a source returns `Err`, `Layers::resolve()` MUST return that error unchanged without calling any source above it.

### Rationale

Each source sees what lies below it, so a source can depend on lower layers; stopping at the first error keeps a failure attributable to one source.

### Success Criteria

**Acceptance Criteria:**

- [ ] Stack `[{"a":1,"b":1}, {"a":2}]` resolves to `{"a":2,"b":1}`; pushed in reverse it resolves to `{"a":1,"b":1}`.
- [ ] A source returning `Ok(None)` leaves the result unchanged.
- [ ] A source returning `Err` makes `load` return that error, and a source above it, holding a per-test `Arc<AtomicUsize>`, is never called.

---

## REQ-CFG-0034: `Layers::resolve` folds layers with `merge` and lists contributors on failure

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0005](requirements.md) item 4.

Amended 2026-12-27 (owner, phase-m, decision D2): the contributor lists are in the details of the `Deserialize` error, as [REQ-CFG-0004](requirements.md) states.

**MUST statements:**

- `Layers::resolve()` MUST start from the empty JSON object `{}`.
- `Layers::resolve()` MUST fold each layer onto the accumulated value with `merge` from [REQ-CFG-0024](requirements.md).
- On a deserialise failure, the details of the `Deserialize` error MUST list the files and variables that contributed to the value (REQ-CFG-0004 criterion 7).

### Rationale

One fold with one merge function gives every stack the same layering; listing contributors lets a user find the file or variable at fault after the merge has erased origins.

### Success Criteria

**Acceptance Criteria:**

- [ ] An empty stack loads a `#[serde(default)]` struct as its default.
- [ ] A load over an existing `default.json` and an empty `local.json` that fails to deserialise lists both files in the details of the `Deserialize` error.

---

## REQ-CFG-0035: `Layers::load` deserialises the final value once

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0005](requirements.md) item 5.

**MUST statements:**

- `Layers::load::<T>()` MUST return the result of `resolve()` followed by `Resolved::deserialize::<T>()`.
- `Resolved::deserialize::<T>()` MUST call `serde_json::from_value::<T>` exactly once, on the final value.

### Rationale

No layer is deserialised into `T` on its own ([ADR-CFG-0002](architecture.md) item 4), so a partial layer need not be a complete `T`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `T` whose `Deserialize` increments a per-test `Arc<AtomicUsize>` is deserialised once for a three-layer stack.
- [ ] Inspection: `Layers::load` calls `resolve` and then `Resolved::deserialize`.

---

## REQ-CFG-0006: `FileSource` reads one file

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32): `EnvSource` moved to
[REQ-CFG-0036](requirements.md) and `ValueSource` to
[REQ-CFG-0037](requirements.md). An absent required file is
`ConfigError::MissingDefault`, owned by [REQ-CFG-0020](requirements.md). A
`.json` file keeps the parsing and error rules of [REQ-CFG-0001](requirements.md)
and [REQ-CFG-0004](requirements.md). A leaf is inside an accepted path when
its path equals it or lies under it; without `.accepts`, every key is allowed.
Each built-in source implements `LayerSource` ([REQ-CFG-0005](requirements.md)).

**MUST statements:**

- `FileSource::new(path)` MUST parse the file by its extension, as [REQ-CFG-0011](requirements.md) states.
- When the path exists but is not a regular file, `FileSource` MUST return `ConfigError::Read`.
- When the file of a `FileSource` built with `.optional()` is absent, its `load` MUST return `Ok(None)`.
- When `.accepts(paths)` is set and a leaf lies outside every accepted path, `FileSource` MUST return `ConfigError::UnknownKey { path, key }`.

### Rationale

These are the sources the template and sc-agent use. `accepts` is sc-agent's per-file key set (REQ-SAG-0019). YAML and TOML are built in behind the `yaml` and `toml` features ([REQ-CFG-0011](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] With `.optional()` an absent file returns `Ok(None)`. A directory at the path returns `Read`.
- [ ] `.accepts([["a"]])` over `{"a":1,"b":2}` returns `UnknownKey` naming `b`; `.accepts([["laya"]])` over `{"laya":{"port":1}}` loads.

---

## REQ-CFG-0036: `EnvSource` applies prefixed and aliased variables from a supplied environment

**Status:** Active  
**Version:** 1.0.1  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0006](requirements.md) items 4 to 6. `EnvSource::new(prefix: impl Into<String>, environment)`
takes the prefix exactly as the consumer gives it (for example `DECIDR_` or
`MY_APP__`) and an explicit `Vec<(OsString, OsString)>`; an empty prefix
matches every variable. `load` passes `app.env_prefix()`. Each overridden path
is reported in provenance under its variable ([REQ-CFG-0041](requirements.md)).

**MUST statements:**

- `EnvSource` MUST treat a variable as an override when its name starts with the prefix, compared literally.
- `EnvSource` MUST apply each override with the key-path, value and apply rules of [REQ-CFG-0026](requirements.md) through [REQ-CFG-0028](requirements.md), in the variable order of [REQ-CFG-0002](requirements.md).
- `.alias(variable, path)` MUST set the value of the variable with exactly that name at `path`, with the value parsing of [REQ-CFG-0027](requirements.md).
- `EnvSource` MUST apply aliases after prefixed variables, in ascending byte order of the variable name.

### Rationale

An environment value and a file value for the same setting reach `T` the same way, through the one merged value; aliases let a consumer keep an established variable name such as `SC_PROJECT`.

### Success Criteria

**Acceptance Criteria:**

- [ ] The REQ-CFG-0026 through REQ-CFG-0028 success criteria pass against `EnvSource::new("MY_APP__", env)`, and with prefix `DECIDR_` the variable `DECIDR_LAYA__PORT=1` sets `{"laya":{"port":1}}`.
- [ ] `.alias("SC_PROJECT", ["project"])` with `SC_PROJECT=x` sets `{"project":"x"}`.
- [ ] `MY_APP__A__B=2` over a base `{"a":1}` returns `Override`.

---

## REQ-CFG-0037: `ValueSource` contributes a caller-built value

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-CFG-0006](requirements.md) item 7. It serves defaults and parsed command-line flags; `sc-config` does not parse command lines.

**MUST statements:**

- `ValueSource::new(source, value)` MUST contribute `value` as one layer whose provenance source is `source`.

### Rationale

A program that parses its own flags or computes defaults adds them as a layer without writing a source.

### Success Criteria

**Acceptance Criteria:**

- [ ] A stack `[ValueSource::new(Source::flag("port"), {"port":1})]` resolves to `{"port":1}` with the row for `port` reported from that source.

---

## REQ-CFG-0007: Provenance source types

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36): the rows of `Resolved::rows()`
moved to [REQ-CFG-0041](requirements.md).

This item covers the source types of the provenance in `Resolved`
([REQ-CFG-0033](requirements.md) through [REQ-CFG-0035](requirements.md)).
A consumer's own kind uses `Custom`.

```rust
#[derive(Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum SourceKind { File, Env, Flag, Default, Custom(String) }
impl std::fmt::Display for SourceKind { /* ... */ }

#[derive(Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Source { pub kind: SourceKind, pub name: String }
impl std::fmt::Display for Source { /* ... */ }
impl Source {
    pub fn file(path: impl AsRef<std::path::Path>) -> Self;
    pub fn env(variable: impl Into<String>) -> Self;
    pub fn flag(name: impl Into<String>) -> Self;
    pub fn default(name: impl Into<String>) -> Self;
    pub fn custom(kind: impl Into<String>, name: impl Into<String>) -> Self;
}
```

**MUST statements:**

- `sc-config` MUST export `SourceKind` with the attributes, derives, variants and `Display` implementation declared above.
- `sc-config` MUST export `Source` with the attributes, derives, fields, `Display` implementation and constructors declared above.

### Rationale

sc-agent's `config show` needs to say where each setting came from.

### Success Criteria

1. A source with `Source::custom("keychain", "login")` is reported as such.
2. A compile-time test asserts `Source` and `SourceKind` implement `Clone`, `Eq`, `Display` and `Serialize`.

---

## REQ-CFG-0041: `Resolved::rows()` reports the source of each leaf

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0007](requirements.md) items 2 and 3.

A leaf is a scalar, an array, `null` or an empty object of the merged value.

```rust
#[derive(Serialize)]
#[non_exhaustive]
pub struct ResolvedRow { pub path: Vec<String>, pub source: Source, pub value: serde_json::Value }
```
A row's `path` is the leaf's segments and its `value` the JSON value; an
environment leaf's source names its variable.

**MUST statements:**

- `Resolved::rows()` MUST return a list, sorted by path, that holds one `ResolvedRow { path, source, value }` for each leaf.
- The `source` of a row MUST be the source of the highest layer that set that leaf.
- `sc-config` MUST export `ResolvedRow` with the attributes, derive and fields declared above.

**MUST NOT statements:**

- `Resolved::rows()` MUST NOT return a row for a leaf that a higher layer replaced.

### Rationale

sc-agent's `config show` needs to say where each setting came from.

### Success Criteria

1. Stack `[file {"a":{"b":1,"c":2}}, env MY_APP__A__B=3]` gives rows
   `a.b` from `MY_APP__A__B` with `3` and `a.c` from the file with `2`.
2. Stack `[{"a":{"b":1}}, {"a":5}]` gives a row for `a` and none for `a.b`.
3. `serde_json::to_value(rows)` succeeds.

---

## REQ-CFG-0008: `load` runs on the layered engine

**Status:** Active  
**Version:** 1.0.2  
**Last Updated:** 2026-12-27  

### Requirement Statement

Repaired 2026-12-27 (owner, phase-m, D25): the two obligations are listed one
per statement, and the behaviour reference names the records split from
REQ-CFG-0001, REQ-CFG-0002 and REQ-CFG-0004. Repointed 2026-12-27 (owner, phase-m, D32): the engine reference names the records split from REQ-CFG-0005, and the behaviour reference adds the records split from REQ-CFG-0003.

**MUST statements:**

- `load` MUST resolve its configuration through `Layers` ([REQ-CFG-0033](requirements.md) through [REQ-CFG-0035](requirements.md)).
- `load` MUST behave as [REQ-CFG-0001](requirements.md) through [REQ-CFG-0004](requirements.md) and [REQ-CFG-0021](requirements.md) through [REQ-CFG-0032](requirements.md) state.

### Rationale

Running `load` on the engine leaves one pipeline.

### Success Criteria

**Acceptance Criteria:**

- [ ] Every existing test in `crates/sc-config/tests` passes without edits.
- [ ] Inspection: the body of `load` builds a `Layers` stack and calls `Layers::load`.

---

## REQ-CFG-0009: `ConfigError` is the crate's one non-exhaustive error type

**Status:** Active
**Version:** 3.0.0
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `ConfigError` is the enum
generated by `sc_error::error_codes!` ([NFR-CFG-0005](requirements.md)). A
generated variant holds only scalar values, so a variant can no longer keep a
field such as the `std::io::Error` `source` or a list of files; the third
statement now requires one distinct variant per failure instead of unchanged
fields. A fallible function may also return `sc_error::Error`
([NFR-RUN-0009](../requirements.md)).

**MUST statements:**

- `ConfigError` MUST be the only error type that `sc-config` defines.
- `ConfigError` MUST be `#[non_exhaustive]`.
- Each failure in the table of [REQ-CFG-0004](requirements.md) MUST have its own variant of `ConfigError`.

### Rationale

One error type keeps the actionable-error contract of REQ-CFG-0004 for the
new paths. `#[non_exhaustive]` lets the next variant land without breaking
callers. Repaired 2026-12-10 into one statement per obligation and split:
the added variants are [REQ-CFG-0019](requirements.md), and which variant
certain failures return is [REQ-CFG-0020](requirements.md). The obligations
are unchanged apart from the `Write` variant (architect ruling, 2026-12-10,
GitHub #419).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test outside the crate matches `ConfigError` with a wildcard arm.
- [ ] For each failure in the REQ-CFG-0004 table, a test triggers it and matches a `ConfigError` variant that no other failure produces.

---

## REQ-CFG-0019: `ConfigError` has the added variants

**Status:** Active
**Version:** 2.0.1
**Created:** 2026-12-10
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `ConfigError` is generated by `sc_error::error_codes!`, whose variants hold plain values only. `SourceFailed` carries its origin as text, the `paths` of `AmbiguousFile` move to the error's details, and each code is the variant's `wire` code returned by `code()`.

**MUST statements:**

- `ConfigError` MUST have each of the added variants, with the fields listed for it.
- `code()` MUST return, for each of the added variants, the code listed for it.
- The [ADR-CFG-0001](architecture.md) error inventory MUST give a recovery step for each of the added variants.
- The `Display` text of each of the added variants MUST name the path, key or source that the variant carries.

### Rationale

Split from REQ-CFG-0009 on 2026-12-10; the obligations are unchanged apart
from `Write`, added by architect ruling, 2026-12-10 (GitHub #419), for every
`write_file` failure. The added variants, besides those of
[REQ-CFG-0004](requirements.md):

| Variant | Code |
|---|---|
| `UnknownKey { path, key }` | `CFG.UNKNOWN_KEY` |
| `SourceFailed { origin, message }` (`origin` the source name as text) | `CFG.SOURCE` |
| `AmbiguousFile {}` (the matching paths in the details) | `CFG.AMBIGUOUS_FILE` |
| `UnsupportedFormat { path, extension, feature }` | `CFG.UNSUPPORTED_FORMAT` |
| `Write { path, message }` | `CFG.WRITE` |

`AmbiguousFile` is returned as [REQ-CFG-0042](requirements.md)
states, `UnsupportedFormat` as [REQ-CFG-0011](requirements.md) and
[REQ-CFG-0013](requirements.md) state, and `Write` as
[REQ-CFG-0016](requirements.md) and [REQ-CFG-0018](requirements.md) state.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each added variant is triggered by a test that asserts its `code()` and that its `Display` names the carried path, key or source.

---

## REQ-CFG-0020: Which variant a source failure and an absent required file return

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- A consumer's `LayerSource` MUST report its own failure as `ConfigError::SourceFailed`.
- `sc-config` MUST return `ConfigError::MissingDefault` for any absent required file.

### Rationale

Split from REQ-CFG-0009 on 2026-12-10; the obligations are unchanged.
`MissingDefault` is REQ-CFG-0004 failure 1, applied to every required file,
not only `default.json`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test `LayerSource` that fails surfaces as `SourceFailed` carrying its message.
- [ ] A required `FileSource` whose file is absent returns `MissingDefault` naming that path.

---

## REQ-CFG-0010: `StandardLayers` loads its slots in one fixed order

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36): the context and folders moved to
[REQ-CFG-0038](requirements.md), the per-product files and `accepts` to
[REQ-CFG-0039](requirements.md), and the `Env` slot prefixes and aliases to
[REQ-CFG-0040](requirements.md).

This item covers `StandardLayers`, the stack products use
([ADR-CFG-0005](architecture.md)). `StandardLayers::new(ctx: StandardContext)`
has one method per slot, each taking `self` and returning `Self`:
`.defaults(value)`, `.system()`, `.user()`, `.project()`, `.local()`,
`.env(prefixes)`, `.flags(value)`. A slot not called is not loaded.
`.load::<T>()` and `.resolve()` build the stack and return what `Layers` does
([REQ-CFG-0033](requirements.md) through [REQ-CFG-0035](requirements.md)).
There is no way to reorder slots.

**MUST statements:**

- `sc-config` MUST export the public `#[non_exhaustive]` enum `Slot` with the variants `Defaults`, `System`, `User`, `Project`, `Local`, `Env` and `Flags`, in that order from lowest to highest precedence.
- `StandardLayers` MUST load the called slots in `Slot` order, whatever order the slot methods were called in.
- A second call of the same slot method MUST replace the earlier call of that method.
- `.insert(above: Slot, source: impl LayerSource + 'static)` MUST place the source directly above the named slot, after every source inserted above that slot earlier.

### Rationale

If each product picks its own order and paths, products built on
`sc-config` behave differently. One builder with fixed slots and
consumer-given names (family, products, env prefix, aliases) makes them
behave the same.

### Success Criteria

Tests use temporary directories passed with `with_home`,
`with_system_dir` and `with_project_root`.

1. A value set in every slot resolves to the `Flags` value; with `Flags`
   removed, to `Env`; and so on down to `Defaults`. Calling the slot
   methods in reverse order gives the same result.
2. `.flags(a)` then `.flags(b)` resolves to `b`.
3. A source inserted above `Slot::User` overrides the user file and is
   overridden by the project file.

---

## REQ-CFG-0038: `StandardContext` sets the folders of the standard slots

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0010](requirements.md) items 5 and 6.

`StandardContext::new(family: AppName, products: Vec<AppName>,
environment: Vec<(OsString, OsString)>)` names the folder and the files.
`.with_home(dir)`, `.with_system_dir(dir)` and `.with_project_root(dir)` set
the folders. The `System` folder is the system dir; the `Project` and `Local`
folders are `<project_root>/.<family>/`. There is no per-tool sub-folder.
The home variable is the variable that relocates the user folder.

**MUST statements:**

- The name of the home variable MUST be `family.env_prefix()` with its trailing `__` replaced by `_HOME`.
- The `User` folder MUST be the first that is set of: `with_home(dir)`; the home variable when it is set and non-empty in the context's environment; `<home>/.<family>/`, where `<home>` is `USERPROFILE` on Windows and `HOME` elsewhere in the context's environment.
- A slot whose folder is not set MUST read nothing.

**MUST NOT statements:**

- `StandardLayers` MUST NOT apply the home variable as an environment override.

### Rationale

The folder layout `~/.<family>/<product>.<ext>` is the one sc-agent uses. The
owner ruled on 2026-11-28 that consumers move their files into this layout,
so there is no per-tool sub-folder. The home variable lets a user relocate
the user folder; it is not a setting.

### Success Criteria

1. An unset system dir, home or project root reads nothing for that slot.
2. With no `with_home` and `HOME` (or `USERPROFILE` on Windows) set to a
   temporary directory in the context's environment, `.user()` reads
   `<home>/.<family>/`. With `SC_AGENT_HOME` also set to another temporary
   directory, `.user()` reads that directory instead. With
   `with_home(dir)` also set, it reads `dir`.
3. With family `sc-agent`, prefix `SC_AGENT_` and `SC_AGENT_HOME` set, the
   result has no `home` key.

---

## REQ-CFG-0039: `StandardLayers` reads each product's file and local file in every folder

**Status:** Active  
**Version:** 1.0.1  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0010](requirements.md) items 7 and 8.

`<ext>` is chosen per stem by [REQ-CFG-0042](requirements.md).
`<product>` and `<product>.local` are different stems, so `settings.yaml`
beside `settings.local.json` is allowed. In the system and user folders both
files belong to that folder's slot. A product not in the context is ignored
by `.accepts`.

**MUST statements:**

- In each folder, `StandardLayers` MUST read the product files in this order: every `<product>.<ext>` in product-list order, followed by every `<product>.local.<ext>` in product-list order.
- In the folder `<project_root>/.<family>/`, a product file MUST belong to the `Local` slot when its stem is `<product>.local`, and otherwise to the `Project` slot.
- `StandardLayers` MUST read each of these files as an optional `FileSource`.
- `.accepts(product, paths)` MUST apply `FileSource::accepts` with `paths` to the files of that product in every slot.

### Rationale

Reading the product files in list order lets a later product refine an
earlier one, and reading the local files last lets a per-machine file win.

### Success Criteria

1. With family `sc-agent` and products `[sc-agent, decidr]`,
   `decidr.json` overrides `sc-agent.json` in the same folder, and
   `decidr.local.json` in the project folder overrides both.
2. `.accepts("decidr", [["model"]])` with `decidr.json` holding `log_root`
   returns `UnknownKey`.
3. A folder with no product file loads without error.

---

## REQ-CFG-0040: The `Env` slot applies prefixes in list order, then aliases

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0010](requirements.md) items 2 and 9.

`prefixes` is the consumer's list of literal env prefixes, one per product,
each applied as [REQ-CFG-0036](requirements.md) states.

**MUST statements:**

- `.env(prefixes)` MUST apply the prefixes in list order, so a variable under a later prefix wins.
- The `Env` slot MUST apply every alias after all prefixed variables, whatever the call order.
- A call of `.alias(variable, path)` MUST fill the `Env` slot even when `.env` is not called.

### Rationale

Products share one environment, so a later product's prefix refines an
earlier one; an alias names one exact variable and so wins over prefixes.

### Success Criteria

1. `.env(["A_", "B_"])` with `A_X=1` and `B_X=2` gives `x` = `2`.
2. `.alias("SC_PROJECT", ["project"])` with no `.env` call and
   `SC_PROJECT=p` gives `project` = `"p"`. With `.env(["SC_AGENT_"])` also called and
   `SC_AGENT_PROJECT=q`, `project` is still `"p"`.

---

## REQ-CFG-0011: `FileSource` picks the parser by extension

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36): the `StandardLayers` file
probe moved to [REQ-CFG-0042](requirements.md), the parser output and
encoding to [REQ-CFG-0043](requirements.md), the format table to
[REQ-CFG-0044](requirements.md), and the feature-independent surface to
[REQ-CFG-0045](requirements.md).

This item covers how `FileSource` ([REQ-CFG-0006](requirements.md)) handles
file formats. The format table:

| Extension | Parser | Feature |
|---|---|---|
| `.json` | `serde_json` | none (always) |
| `.yaml`, `.yml` | `serde-saphyr` | `yaml` |
| `.toml` | `toml` | `toml` |

**MUST statements:**

- `FileSource` MUST pick the parser that the format table lists for the path's extension, compared ASCII case-insensitively.
- For a `.yaml`, `.yml` or `.toml` path whose feature is not enabled, `FileSource` MUST return `ConfigError::UnsupportedFormat { path, extension, feature }` naming that feature.
- `FileSource` MUST make the `UnsupportedFormat` check before the absent-file check, so `.optional()` does not hide it.
- `FileSource` MUST read a path whose extension is not in the format table, or that has no extension, as JSON.

### Rationale

Reading a path with an unknown extension as JSON breaks no existing caller:
the only consumer outside this crate, sc-agent
(`crates/sc-agent/src/lib.rs`), passes `sc-agent.json`, `decidr.json` and
`decidr.local.json` (checked 2026-11-28 with `grep -rn "FileSource::new"`
over sc-runtime and sc-agent).

Owner request (GitHub #165, verbatim): "expose yml parsing and create
sc-config wheel that supports .sc/ config yml parsing in addition to yml
parsing options for consuming sc-runtime apps". GitHub #152 asks for TOML
for hand-edited files that need comments.

### Success Criteria

Tests run with `--all-features` unless stated.

1. Built without `yaml`, `FileSource::new("a.yaml").optional()` returns
   `UnsupportedFormat` naming `yaml`, whether or not the file exists.
2. `FileSource::new("a.conf")` and `FileSource::new("a")` holding
   `{"x":1}` load `x` = `1` as JSON in every build.
3. `FileSource::new("A.YAML")` holding `x: 1` loads `x` = `1`.

---

## REQ-CFG-0042: `StandardLayers` probes each stem with the enabled extensions

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0011](requirements.md) item 5. Amended by decision D2: the paths of `AmbiguousFile` are in the error's details.

A stem is `<product>` or `<product>.local` ([REQ-CFG-0039](requirements.md)).
The enabled extensions are `.json` always, `.yaml` and `.yml` with the `yaml`
feature, and `.toml` with the `toml` feature.

**MUST statements:**

- For each stem in a folder, `StandardLayers` MUST look for one file per enabled extension.
- When no file exists for a stem, `StandardLayers` MUST read nothing for that stem.
- When two or more files exist for one stem in one folder, `StandardLayers` MUST return `ConfigError::AmbiguousFile` with every path found, in byte order, in the error's details.

**MUST NOT statements:**

- `StandardLayers` MUST NOT look for a file whose extension's feature is not enabled.

### Rationale

Refusing two files for one stem avoids a silent precedence rule between
formats. Not probing disabled extensions keeps a default build behaving
exactly as before formats were added.

### Success Criteria

1. `x.json` and `x.yaml` in one project folder return `AmbiguousFile` with
   both paths; so do `x.yaml` and `x.yml`. `x.yaml` with `x.local.json`
   loads, the local file winning.
2. Default-feature build: a project folder holding `p.json` and `p.yaml`
   loads `p.json` and ignores `p.yaml`.

---

## REQ-CFG-0043: Every format parses to one `serde_json::Value`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0011](requirements.md) items 2 and 6. Merge, `accepts`, provenance and deserialisation never
see the format ([ADR-CFG-0002](architecture.md)).

**MUST statements:**

- Each parser MUST return the file content as one `serde_json::Value`.
- The YAML parser and the TOML parser MUST accept a UTF-8 byte-order mark at the start of a file.
- For YAML or TOML content that is not valid UTF-8, `FileSource` MUST return `ConfigError::Parse`, as for JSON.

### Rationale

Parsing to `serde_json::Value` keeps one merge and one deserialise for all
formats.

### Success Criteria

Tests run with `--all-features`.

1. One document written as JSON, YAML and TOML, with no null value (TOML
   has none), resolves to equal values and equal provenance rows apart
   from the path.
2. A YAML file and a TOML file that start with the bytes `EF BB BF` load.
3. A YAML file holding the bytes `FF FE 00` returns `Parse`.

---

## REQ-CFG-0044: One private table names every file format

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0011](requirements.md) item 8. The table has one row per extension: extension, feature, and
parser function returning `serde_json::Value`. `FileSource` dispatch, the
probe list of [REQ-CFG-0042](requirements.md) and the `UnsupportedFormat`
text all read it.

**MUST statements:**

- The format table MUST be the only place in `crates/sc-config/src` that maps a file extension to a parser or a feature.

**MUST NOT statements:**

- The format table MUST NOT be public.

### Rationale

One table makes adding a format a one-row change.

### Success Criteria

1. Inspection of `crates/sc-config/src`: `FileSource` dispatch, the probe list of REQ-CFG-0042 and the `UnsupportedFormat` text each read the format table, and no other code matches on an extension.
2. The public-API snapshot `docs/api/sc-config.txt` names no format table.

---

## REQ-CFG-0045: Format features do not change the error type or `load`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D36) from [REQ-CFG-0011](requirements.md) items 7 and 9.

**MUST statements:**

- `ConfigError::AmbiguousFile` MUST exist in every build, whatever features are enabled.
- `ConfigError::UnsupportedFormat` MUST exist in every build, whatever features are enabled.
- `load` MUST read only `config/default.json` and `config/local.json` ([REQ-CFG-0001](requirements.md)), whatever features are enabled.

### Rationale

Cargo unifies features across one build, so a variant or a `load` behaviour
that depended on a format feature would change under a caller that never
asked for it.

### Success Criteria

1. A default-feature build compiles a match on `ConfigError::AmbiguousFile` and `ConfigError::UnsupportedFormat`.
2. The explicit `load`-equivalent `Layers` stack with `config/default.yaml`
   and no `default.json`, built with `--all-features`, returns
   `MissingDefault`.

---

## REQ-CFG-0012: YAML and TOML input limits and typed errors

**Status:** Active  
**Version:** 1.0.0  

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
   `Parse`. The other limits of the library's default budget (for example
   its node, event and total-scalar-size limits) also apply; a breach of
   any of them is reported as `Parse`; their values are the library's and
   are not part of this crate's contract.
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

## REQ-CFG-0013: `write_file` picks the output format by extension

**Status:** Active
**Version:** 0.1.1
**Created:** 2026-12-10
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `sc_config::write_file` MUST write `value` to `path` in the format that the format table assigns to the extension of `path`.
- When the extension of `path` is not in the format table, or `path` has no extension, `sc_config::write_file` MUST write `value` as JSON.
- When the format table names a Cargo feature for the extension of `path` and that feature is not enabled, `sc_config::write_file` MUST return `ConfigError::UnsupportedFormat` naming that feature.

### Rationale

Owner ruling, 2026-12-10 (GitHub #419): atm-bd writes `.claude/agents/registry.yaml` and a TOML install record, so `sc-config` gains `write_file(path, value: &serde_json::Value) -> Result<(), ConfigError>`, which writes one file (one layer). Writes use the same format table as reads ([REQ-CFG-0011](requirements.md) and [REQ-CFG-0044](requirements.md)), so a path is written in the format it is read in: `.toml` needs the `toml` feature and `.yaml` and `.yml` need the `yaml` feature. Comments in an existing file are not kept; preserving them is out of scope.

### Success Criteria

**Acceptance Criteria:**

- [ ] Built with `--all-features`, one value written to `a.json`, `a.yaml`, `a.yml` and `a.toml` reads back through `FileSource` as an equal value from each file.
- [ ] `write_file("a.conf", v)` and `write_file("a", v)` each write a file that `serde_json` parses to `v`.
- [ ] Built without `yaml`, `write_file("a.yaml", v)` returns `UnsupportedFormat` naming `yaml`.

---

## REQ-CFG-0014: `write_file` keeps key order

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `sc_config::write_file` MUST write the keys of each object in `value` in the order they have in `value`.
- When `value` was read from a file by `sc-config`, `sc_config::write_file` MUST write each object's keys in the order that file holds them.

### Rationale

Owner ruling, 2026-12-10 (GitHub #419): a file read and written back keeps its key order, so a tool's edit to one key shows as a one-line change. `serde_json` and `toml` are each built with their `preserve_order` feature for this ([ADR-CFG-0003](architecture.md), amended 2026-12-10).

### Success Criteria

**Acceptance Criteria:**

- [ ] A value with keys `b`, `a`, `c` in that order is written to `.json`, `.yaml` and `.toml` files with the keys in that order.
- [ ] A YAML file with keys `z`, `y`, `x`, read by `FileSource` and written back by `write_file`, holds the keys `z`, `y`, `x` in that order.

---

## REQ-CFG-0015: `write_file` replaces the destination atomically

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-11
**Owner:** sc-runtime maintainers

### Requirement Statement

Definitions: The destination is `path` after following symbolic links, or `path` itself when it is not a symbolic link.

**MUST statements:**

- `sc_config::write_file` MUST write the new content to a temporary file in the directory that holds the destination.
- `sc_config::write_file` MUST replace the destination by renaming that temporary file over it.

- When the destination already exists, `sc_config::write_file` MUST preserve its permission bits.
- When `path` is a symbolic link, `sc_config::write_file` MUST leave that symbolic link in place.

### Rationale

Owner rulings, 2026-12-10 (GitHub #419) and 2026-12-11. Existing permissions and symbolic links survive replacement; new files retain the existing creation behavior. A reader never sees a half-written file, because a rename within one directory replaces the target in one step. What a failed write returns and leaves behind is [REQ-CFG-0018](requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] After a successful write, the destination holds the new content and no temporary file remains.
- [ ] On Unix, writing over a file with mode `0600` leaves its mode `0600`.
- [ ] Writing through a symbolic link updates its resolved target while the link remains in place.

---

## REQ-CFG-0016: `write_file` refuses a value TOML cannot represent

**Status:** Active
**Version:** 0.2.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- When `path` selects TOML and `value` contains a null at any depth, `sc_config::write_file` MUST return `ConfigError::Write` naming `path`.
- When `path` selects TOML and `value` is not an object, `sc_config::write_file` MUST return `ConfigError::Write` naming `path`.

**MUST NOT statements:**

- When `sc_config::write_file` refuses a value that TOML cannot represent, it MUST NOT create or change any file.

### Rationale

Owner ruling, 2026-12-10 (GitHub #419): TOML has no null and its document root is a table, so such a value is refused with a typed error rather than written lossily. Architect ruling, 2026-12-10: one variant, `ConfigError::Write` ([REQ-CFG-0019](requirements.md)), covers every write failure, this one included.

### Success Criteria

**Acceptance Criteria:**

- [ ] `write_file("a.toml", {"x": null})`, `write_file("a.toml", {"x": [1, null]})` and `write_file("a.toml", [1])` each return `Write` whose `Display` names `a.toml`, and no file exists at `a.toml` afterwards.
- [ ] Over an existing `a.toml`, `write_file("a.toml", {"x": null})` leaves its bytes unchanged.

---

## REQ-CFG-0018: A failed write returns `ConfigError::Write` and leaves the file as it was

**Status:** Active
**Version:** 0.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- When writing or renaming the temporary file fails, `sc_config::write_file` MUST return `ConfigError::Write` naming `path`.
- When writing or renaming the temporary file fails, `sc_config::write_file` MUST leave the file at `path` unchanged.

**MUST NOT statements:**

- When writing or renaming the temporary file fails, `sc_config::write_file` MUST NOT leave the temporary file in the directory that holds `path`.

### Rationale

Owner ruling, 2026-12-10 (GitHub #419): if writing fails, the original file is unchanged and no temporary file remains. Architect ruling, 2026-12-10: the error is `ConfigError::Write` ([REQ-CFG-0019](requirements.md)). The temporary file and the rename are [REQ-CFG-0015](requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] With a test that makes the write fail after the temporary file is created, `write_file` returns `Write` naming the path, the original file's bytes are unchanged, and the directory holds no other file.
- [ ] Writing into a directory that does not exist returns `Write` naming the path.

---

## NFR-CFG-0001: Public API returns `Result<T, ConfigError>` or `Result<T, sc_error::Error>`

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R3): `ConfigError` is
the enum generated by `sc_error::error_codes!` ([NFR-CFG-0005](requirements.md),
variants in [REQ-CFG-0004](requirements.md)), and a fallible function may return `sc_error::Error` instead, as
[NFR-RUN-0009](../requirements.md) allows. Version 2.0.0 divides the former
record by concern: this record keeps the error return type; the panic rule is
[NFR-CFG-0007](requirements.md); the stricter assert and `std::env::vars()`
rules are [NFR-CFG-0008](requirements.md). The obligations are unchanged.

This item binds all code under `crates/sc-config/src`. Implementations of
standard traits on public types (`Display`, `Debug`, `std::error::Error`,
`From`) are not public methods for this item. In Rust the return type below is
the discriminated union the design calls for: the caller receives either the
value or a typed error and must handle both.

Decided: Only an operation that can fail returns a `Result`.
`Layers::new`, `FileSource::new` and `EnvSource::new` compose the caller's
explicit sources without reading them, so they return their source or stack
values directly. `AppName::new` can fail and returns
`Result<AppName, ConfigError>`.

**MUST statements:**

- Every public function and public method of `sc-config` that can fail MUST return `Result<T, ConfigError>` or `Result<T, sc_error::Error>`.

**MUST NOT statements:**

- A public function or method of `sc-config` MUST NOT return `Option` to signal failure.
- A public function or method of `sc-config` MUST NOT return an opaque error type.
- A public function or method of `sc-config` MUST NOT report failure by printing or logging.

### Rationale

The design states this directly for `sc-config`: every method returns a
discriminated union. Configuration is loaded at the top of `main`, before
logging or any error reporting exists, so a failure reported by printing or
as `None` gives the generated `main.rs` nothing to turn into one clear line
and an exit code.

### Success Criteria

1. Inspection of every `pub fn` in `crates/sc-config/src` that can fail: the
   return type is `Result<_, ConfigError>` or `Result<_, sc_error::Error>`.
   Standard trait implementations are outside this check. `Layers::new`
   cannot fail and returns `Layers`. `AppName::new` can fail and returns
   `Result<AppName, ConfigError>`.
2. The same inspection finds no public signature that returns `Option` for
   an operation that can fail, and none that names `anyhow::Error` or
   `Box<dyn Error>`.
3. `grep -rnE "println!|eprintln!|tracing::|log::" crates/sc-config/src`
   prints no line outside `#[cfg(test)]` modules.

---

## NFR-CFG-0007: No public `sc-config` function panics

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  

### Requirement Statement

Split from [NFR-CFG-0001](requirements.md) 1.0.0 entries 3, 4, 7 and 8 on
2026-12-27 (ruling pyr R3); the obligations are unchanged. The panic rule for
the library crates is owned by [NFR-RUN-0009](../requirements.md); this item
applies it to `crates/sc-config/src`. Implementations of standard traits on
public types (`Display`, `Debug`, `std::error::Error`, `From`) are covered.
Code inside `#[cfg(test)]` modules and under `crates/sc-config/tests/` is
exempt from the banned-construct and indexing statements. A banned panic
construct is any of `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`,
`unimplemented!` or panicking `[]` indexing. There is no allowance for a
commented exception.

**MUST statements:**

- Where code reachable from a public function of `sc-config` accesses a slice, string, `Vec` or `serde_json::Value`, it MUST use `get`, pattern matching or iterators.

**MUST NOT statements:**

- A public function or method of `sc-config` MUST NOT panic for any app name, directory path, file content or environment content, including environment variables that are not valid Unicode.
- Code reachable from a public function of `sc-config` MUST NOT use a banned panic construct.

### Rationale

Configuration is loaded at the top of `main`, before logging exists. A panic
there prints a Rust backtrace to a user whose actual mistake is a typo in a
JSON file, and an agent driving the program gets output it cannot parse.

### Success Criteria

1. `grep -rnE
   "\.unwrap\(\)|\.expect\(|panic!|unreachable!|todo!|unimplemented!"
   crates/sc-config/src` prints no line outside `#[cfg(test)]` modules, or
   each remaining match is shown by review to be unreachable from a public
   function. A comment on the line is not grounds for accepting a match.
2. Inspection of code reachable from a public function in
   `crates/sc-config/src` finds no `[` index expression on a slice, string,
   `Vec` or `serde_json::Value`.
3. A test feeds each of these to the explicit `load`-equivalent `Layers` stack and asserts the call returns
   `Err(ConfigError)` and does not panic: an empty `default.json`; a
   `default.json` containing the bytes `FF FE 00`; a `default.json` truncated
   mid-object (`{"a":`); a config directory path that does not exist.
4. A test feeds a `default.json` whose top-level value is an array (`[1,2]`)
   plus override `MY_APP__A=1` for app `my-app` and asserts `Err`, no panic.
5. A test feeds override values `{`, `]`, a 1 MB string of `[` characters, and
   the empty value, and asserts each call returns (`Ok` or `Err`) without
   panicking.
6. `cargo test -p sc-config` reports no test that fails with "panicked".

---

## NFR-CFG-0008: `sc-config` uses no assert macros and no `std::env::vars()`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-27  
**Last Updated:** 2026-12-27  

### Requirement Statement

Split from [NFR-CFG-0001](requirements.md) 1.0.0 entries 5, 6 and 8 on
2026-12-27 (ruling pyr R3); the obligations are unchanged. Both are stricter
than the repository rule of [NFR-RUN-0009](../requirements.md) and decided in
this document. `std::env::vars()` panics on a variable that is not valid
Unicode, so non-test code uses `std::env::vars_os()` instead. Code inside
`#[cfg(test)]` modules and under `crates/sc-config/tests/` is exempt from the
assert statement.

**MUST NOT statements:**

- Code reachable from a public function of `sc-config` MUST NOT use `assert!`, `assert_eq!` or `assert_ne!`.
- Non-test code of `sc-config` MUST NOT call `std::env::vars()`.

### Rationale

An assert is a panic with a condition, so it carries the same outage and
unparseable-failure risk as the banned constructs of
[NFR-CFG-0007](requirements.md). An environment may hold a variable that is
not valid Unicode, and `std::env::vars()` panics on it.

### Success Criteria

1. `grep -rnE "assert(_eq|_ne)?!" crates/sc-config/src` prints no line
   outside `#[cfg(test)]` modules, or each remaining match is shown by review
   to be unreachable from a public function.
2. `grep -rn "env::vars()" crates/sc-config/src` returns no match.

---

## NFR-CFG-0002: `sc-config` depends on `serde`, `serde_json` and `sc-error`, plus two optional format crates

**Status:** Active
**Version:** 3.0.0
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-004, ANC-006): `sc-error` is added to the dependency list, because `ConfigError` is generated by `sc_error::error_codes!` ([NFR-CFG-0005](requirements.md)); its version requirement is owned by [REQ-RUN-0708](../requirements.md).

**MUST statements:**

- The `[dependencies]` table of `crates/sc-config/Cargo.toml` MUST contain exactly the keys `serde`, `serde_json`, `sc-error`, `serde-saphyr` and `toml`.
- The `serde-saphyr` entry MUST set `optional = true`.
- The `toml` entry MUST set `optional = true`.

### Rationale

This item binds `crates/sc-config/Cargo.toml`. It is the owner of the list of
third-party crates `sc-config` may depend on. The edges between the crates of
this workspace, the forbidden edges, and the boundary manifest under
`boundaries/sc-config/` that encodes them are owned by
[REQ-RUN-0005](../requirements.md), which refers to this item for the
third-party list. The forbidden edges of `sc-config` are `sc-observability`,
`sc-observability-otlp`, `tokio`, `sc-transport`, `sc-command` and
`sc-runtime`; [NFR-CFG-0005](requirements.md) adds the `cargo tree` check.

The design lists exactly `serde` and `serde_json` as the dependencies of
`sc-config`. `sc-config` is the first thing a program calls and is linked
into every CLI as well as every daemon, so it must not pull in an async
runtime or a logging stack. The two format crates are optional, so a default
build has only `serde`, `serde_json` and `sc-error` as direct dependencies. Cargo
unifies features across one build, so when one crate in a build enables
`yaml` or `toml`, every crate in that build that uses `sc-config` gets that
parser. Amended 2026-12-10 (owner ruling, GitHub #419): `serialize` and
`preserve_order` serve `write_file` ([REQ-CFG-0013](requirements.md),
[REQ-CFG-0014](requirements.md)); `preserve_order` adds `indexmap` as a
transitive dependency only. Repaired 2026-12-10 into one statement per
obligation and split: the feature settings of the entries are
[NFR-CFG-0006](requirements.md), the feature and table rules
[NFR-CFG-0004](requirements.md), the error-type rules
[NFR-CFG-0005](requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-config/Cargo.toml`: the `[dependencies]` table has the keys `serde`, `serde_json`, `sc-error`, `serde-saphyr` and `toml` and no others, and `serde-saphyr` and `toml` are optional.
- [ ] `cargo tree -p sc-config -e normal --depth 1`, run with default features, lists `serde`, `serde_json` and `sc-error` as the only direct dependencies.
- [ ] `cargo tree -p sc-config -e normal --depth 1 --all-features` lists `serde`, `serde_json`, `sc-error`, `serde-saphyr` and `toml` as the only direct dependencies.

---

## NFR-CFG-0006: Feature settings of the `sc-config` dependency entries

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-10
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The `serde-saphyr` entry MUST set `default-features = false`.
- The `serde-saphyr` entry MUST set `features = ["deserialize", "serialize"]`.
- The `serde_json` entry MUST enable the feature `preserve_order`.
- The `toml` entry MUST enable the feature `preserve_order`.

### Rationale

Split from NFR-CFG-0002 on 2026-12-10. `serialize` and `preserve_order` are
added by owner ruling, 2026-12-10 (GitHub #419), for `write_file`
([REQ-CFG-0013](requirements.md), [REQ-CFG-0014](requirements.md)).
`toml` needs its own `preserve_order` as well, because its table storage is
sorted otherwise (architect ruling, 2026-12-10, run-mol-kyq.5). Each
`preserve_order` adds `indexmap` as a transitive dependency only
([ADR-CFG-0003](architecture.md), amended 2026-12-10).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-config/Cargo.toml`: the `serde-saphyr` entry has `default-features = false` and `features = ["deserialize", "serialize"]`, the `serde_json` entry's features include `preserve_order`, and the `toml` entry's features include `preserve_order`.

---

## NFR-CFG-0004: `sc-config` features and dependency tables

**Status:** Active
**Version:** 1.3.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-23
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The `[features]` table of `crates/sc-config/Cargo.toml` MUST equal one exact set of entries: {`default = []`, `yaml = ["dep:serde-saphyr"]`, `toml = ["dep:toml"]`}.
- The `[dev-dependencies]` table of `crates/sc-config/Cargo.toml` MUST be exactly one entry: `hexide-testing = { workspace = true }`, which resolves to crates.io version `0.2`.

**MUST NOT statements:**

- `crates/sc-config/Cargo.toml` MUST NOT contain a target-specific dependency table.

### Rationale

Split from NFR-CFG-0002 on 2026-12-10. The `[dev-dependencies]` statement was
corrected on 2026-12-10 by the owner: the table has held `hexide-testing` and
`tokio` since before phase-i, and `tests/process.rs` uses both. Amended
2026-12-20: `hexide-testing` 0.1.0 is published on crates.io from the hexide
repository, and bead run-rm8m removes the local `crates/hexide-testing` copy. Tests create a
private directory under `std::env::temp_dir` and remove it when the test ends.
Amended 2026-12-23 (phase k, beads run-phase-k.waves-wave_1.b8 and
run-phase-k.10): the owner approved publishing `hexide-testing` 0.2.0 and
migrating to it; the tests now use its `child` helper instead of `tokio`, so
`tokio` left the table.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-config/Cargo.toml`: the `[features]` table is as stated, `[dev-dependencies]` holds exactly the one `hexide-testing = { workspace = true }` entry, the workspace `hexide-testing` entry is crates.io version `0.2`, and there is no `[target.*.dependencies]` table.

---

## NFR-CFG-0005: `ConfigError` is generated by `sc_error::error_codes!`

**Status:** Active
**Version:** 2.0.0
**Created:** 2026-12-10
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `ConfigError` is no longer
written by hand. It is the one enum `sc-config` declares with
`sc_error::error_codes!` (crate `sc-error`), the rule
[NFR-RUN-0009](../requirements.md) sets for every published sc-runtime crate.

**MUST statements:**

- `ConfigError` MUST be the enum that the `sc_error::error_codes!` invocation of `sc-config` declares.

**MUST NOT statements:**

- `sc-config` MUST NOT depend on `thiserror`.
- `sc-config` MUST NOT depend on `anyhow`.

### Rationale

Split from NFR-CFG-0002 on 2026-12-10; the obligations are unchanged. The
forbidden workspace edges are stated in [REQ-RUN-0005](../requirements.md);
this record adds only the `cargo tree` check below.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-config/src` finds `ConfigError` declared by an `sc_error::error_codes!` invocation (`pub enum ConfigError;`) and no hand-written `enum ConfigError` or `struct ConfigError`.
- [ ] `cargo tree -p sc-config -e normal --prefix none`, run once without and once with `--all-features`, prints no line beginning with `<name> ` (the crate name followed by a space) for each of `sc-observability`, `sc-observability-otlp`, `tokio`, `sc-transport`, `sc-command`, `sc-runtime`, `thiserror`, `anyhow`. The match is on the start of the line because the first line of the output holds the checkout path, which may itself contain `sc-runtime`.
- [ ] The boundary manifest under `boundaries/sc-config/` and the `sc-lint-boundary` run are checked by the criteria of [REQ-RUN-0005](../requirements.md), [REQ-RUN-0381](../staging/REQ-RUN-0381/requirements.md) and [REQ-RUN-0383](../staging/REQ-RUN-0383/requirements.md).

---

## NFR-CFG-0003: `sc-config` API is synchronous in v0.1

**Status:** Active  
**Version:** 1.0.0  

### Requirement Statement

This item binds all code under `crates/sc-config/src` for the first release
(v0.1).

1. Every public function and method of `sc-config` MUST be synchronous. A call
   to `load` or `Layers::load` reads the files, applies the overrides,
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
   `cargo tree -p sc-config -e normal --prefix none` prints no line beginning
   with `tokio `, `async-std `, `futures ` or `notify `.
3. A test calls `Layers::load` from a plain `#[test]` function with no async
   runtime and asserts it returns `Ok`.
4. A test loads, then rewrites `default.json` with a different value, and
   asserts the value returned by the first load is unchanged and that a second
   explicit load returns the new value.
