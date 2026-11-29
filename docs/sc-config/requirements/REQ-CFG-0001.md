# Requirement: `load` merges `default.json` and `local.json`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0001: `load` merges `default.json` and `local.json`

**Status:** Active  

### Requirement Statement

Definitions: The crate is the `sc-config` crate (`crates/sc-config`). `load` is the function `pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>` that the crate exports. `T` is the caller's type in that signature, and `ConfigError` is the crate's public error enum ([REQ-CFG-0004](REQ-CFG-0004.md)). `config/default.json` is the file `default.json` in the directory `config` resolved against the process's current working directory. `config/local.json` is the file `local.json` in the same directory as `config/default.json`. `serde_json::from_slice` is the `serde_json` function that parses bytes as one JSON document into a `serde_json::Value`. The `default.json` value is the `serde_json::Value` parsed from `config/default.json`, and the `local.json` value is the `serde_json::Value` parsed from `config/local.json`. `merge(base, overlay)` is the function defined in the `merge(base, overlay)` table. The merge is the merging of the `local.json` value over the `default.json` value, and the merged value is the result of the merge. The environment-variable overrides of app `app` are the overrides that [REQ-CFG-0002](REQ-CFG-0002.md) defines for the app name `app`. The final value is the merged value after the environment-variable overrides of app `app` are applied. `serde_json::from_value::<T>` is the `serde_json` function that deserialises a `serde_json::Value` into `T`.

This item covers the file layer of the `sc-config` crate (`crates/sc-config`).
The design fixes the two file names and that `local.json` is gitignored. The
merge rules below are decided in this document. `Loader` runs these rules on
the layered engine without changing them ([REQ-CFG-0008](REQ-CFG-0008.md)).

The exported function `load`:

```rust
pub fn load<T: serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>
```

`app` is an `sc_config::AppName`. Callers construct it with `AppName::new` or
`TryFrom<&str>`. A name that is empty, longer than 64 bytes, or outside ASCII
letters, digits, `-`, and `_` fails in that constructor with
`ConfigError::InvalidName` and stable code `APP.INVALID_NAME`. It does not
reach `load`. The name still selects only the environment-variable prefix
(the rule that the `app` argument does not change which files are read).
Display is `as_str` or `AsRef<str>`. The type does not implement
`Deref`.

When `config/local.json` is absent, the result is built from
`config/default.json` alone. The environment-variable overrides of app `app`
take precedence over both files ([REQ-CFG-0002](REQ-CFG-0002.md)). The `app`
argument selects only the environment-variable prefix.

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

**MUST statements:**

- The crate MUST export the function `pub fn load<T:
  serde::de::DeserializeOwned>(app: AppName) -> Result<T, ConfigError>`.
- `load` MUST read `config/default.json`.
- `config/default.json` MUST exist.
- If `config/default.json` does not exist, `load` MUST return the
  `ConfigError` variant for a missing default file
  ([REQ-CFG-0004](REQ-CFG-0004.md)).
- When `config/local.json` exists, `load` MUST read `config/local.json`.
- `config/default.json` MUST be read as bytes.
- `config/local.json` MUST be read as bytes.
- `config/default.json` MUST be parsed as one JSON document into a
  `serde_json::Value` (`serde_json::from_slice`).
- `config/local.json` MUST be parsed as one JSON document into a
  `serde_json::Value` (`serde_json::from_slice`).
- `load` MUST merge the `local.json` value over the `default.json` value with
  `merge(base, overlay)`.
- After the merge, `load` MUST apply the environment-variable overrides of app
  `app` to the merged value.
- `load` MUST deserialise the final value into `T` with
  `serde_json::from_value::<T>`.
- The deserialisation of the final value into `T` MUST happen exactly once.

**MUST NOT statements:**

- An absent `config/local.json` MUST NOT be an error.
- The `app` argument MUST NOT change which files are read.
- `load` MUST NOT write any file.
- `load` MUST NOT create any file.
- `load` MUST NOT modify any file.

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
   ([REQ-CFG-0004](REQ-CFG-0004.md)).
8. A unit test lists the temporary config directory before and after a load
   and asserts the file names and file contents are unchanged.
9. A unit test loads one temporary config directory twice with an empty
   environment, once for app `my-app` and once for app `other-app`, and
   asserts the two results are equal: the app name does not change which
   files are read (the `app`-argument rule of this record).
