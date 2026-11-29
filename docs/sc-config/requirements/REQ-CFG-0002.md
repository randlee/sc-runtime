# Requirement: Environment overrides named `APP__KEY__KEY`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0002: Environment overrides named `APP__KEY__KEY`

**Status:** Active  

### Requirement Statement

Definitions: The key path of an override is the lower-cased segments of the override's variable name, in order. A variable is an environment variable. The load is the call of `load` or `Loader::load` that applies the overrides, and the app name is the `sc_config::AppName` of the load. The prefix is the environment-variable prefix. The prefix rule gives the app name with every ASCII lower-case letter upper-cased and every `-` replaced by `_`, followed by `__` (two underscores). The `__` split of a string divides the string at every non-overlapping occurrence of `__`, scanning left to right, as Rust's `str::split("__")` does. The split is the `__` split of the part of the variable name after the prefix, and a segment is one part that the split gives. A value that is not an object is a string, number, boolean, array or `null`. `serde_json::from_str::<serde_json::Value>` is the `serde_json` function that parses a string as one JSON value. The override value is the JSON value used for the variable's value. The document is the `serde_json::Value` that the overrides are applied to. The walk is the descent from the document root through the keys `k1` to `k(n-1)`, and the current value is the value the walk has reached. The document is silently restructured when a current value that is not an object is replaced so that the override is applied without an error. `ConfigError` is the crate's public error enum ([REQ-CFG-0004](REQ-CFG-0004.md)).

This item covers the environment layer of the `sc-config` crate
(`crates/sc-config`). The design fixes only that JSON config files have
environment-variable overrides. The naming scheme, the value parsing and the
path rules below are decided in this document. `Loader` runs these rules on
the layered engine without changing them ([REQ-CFG-0008](REQ-CFG-0008.md)).

Overrides are applied to the `serde_json::Value` produced by merging
`config/default.json` and `config/local.json`
([REQ-CFG-0001](REQ-CFG-0001.md)), before that value is deserialised into the
caller's type.

Variable name. App `my-app` gives prefix `MY_APP__`. `_` is already the
character that replaces `-`, so `my_app` yields the same prefix.
`AppName::env_prefix` is the function that implements the prefix rule. The
comparison of a variable's encoded name with the prefix is exact and
case-sensitive. Empty segments, application order, and non-Unicode names or
values are decided below. `OTHER_APP__DAEMON__PORT` and `MY_APP_DAEMON_PORT`
(single underscores) are both ignored for app `my-app`.
`MY_APP__DAEMON__MAX_CONNECTIONS` addresses key `max_connections` inside
object `daemon`. A single `_` is part of the key. A key that contains an ASCII
upper-case letter, or that contains `__`, cannot be addressed by an override.
Array elements cannot be addressed; an array is overridden whole.

Value. When parsing succeeds, `8080` is a number, `true` is a boolean, `null`
is JSON null, `["a"]` is an array, `{"x":1}` is an object and `"8080"` (with
the quotes) is the string `8080`. When parsing fails, `debug` becomes
`"debug"`, `0.0.0.0` becomes `"0.0.0.0"` and the empty value becomes `""`.

Applying an override with key path `k1, k2, ..., kn`. After each of `k1` to
`k(n-1)`, the walk moves to the value at that key. An existing value at `kn`
is replaced whole, whatever its type. An override value that is an object
replaces; it is not merged.

Decided: An application name is `sc_config::AppName`, not a free `&str`.
`AppName::new` accepts only ASCII `A-Z`, `a-z`, `0-9`, `-`, and `_`, length 1
through 64 bytes. Every other string is `ConfigError::InvalidName` with code
`APP.INVALID_NAME`. The only accept and reject list is
`tests/fixtures/app-name-vectors.json`.

Decided: An empty path segment is the cannot-be-applied failure
(`ConfigError::Override`, code `CFG.OVERRIDE`). `MY_APP__`, `MY_APP__A____B`,
and `MY_APP__A__` each return that variant and carry the variable name. The
variable is not ignored.

Decided: Matching variables are applied in ascending order of the
variable name's encoded bytes. Process-environment order is not used. A name
that is a byte-prefix of another is applied first, so
`MY_APP__DAEMON__PORT` wins over `MY_APP__DAEMON` on the keys the longer path
sets.

Decided: A variable whose encoded name starts with the prefix, and whose
name or value is not valid Unicode, returns `ConfigError::NonUnicode` (code
`CFG.NON_UNICODE`) and carries the name as `OsString`. A non-Unicode name
that does not start with the prefix is ignored. The load does not panic and
does not apply a lossy conversion
([NFR-CFG-0001](NFR-CFG-0001.md)).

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

- The environment-variable prefix MUST be the result of the prefix rule for
  the app name.
- A variable whose encoded name starts with the prefix MUST be treated as an
  override.
- Every variable whose name does not start with the prefix MUST be ignored,
  whatever the variable's value.
- The part of the variable name after the prefix MUST be split with the `__` split.
- Each segment that results from the split MUST be converted to ASCII lower
  case.
- The variable's value MUST be parsed with
  `serde_json::from_str::<serde_json::Value>`.
- If parsing the variable's value succeeds, the parsed JSON value MUST be
  used.
- If parsing the variable's value fails, the variable's value MUST be used
  unchanged as a JSON string.
- When an override with key path `k1, k2, ..., kn` is applied, starting at the
  document root, for each of `k1` to `k(n-1)`: if the current value is an
  object that lacks the key, an empty object MUST be created at the lacking
  key.
- If the current value at any step of the walk from `k1` to `k(n-1)`,
  including the root, is not an object, the load MUST fail with the `ConfigError` variant
  for an override that cannot be applied ([REQ-CFG-0004](REQ-CFG-0004.md)).
- At the last object of the walk, key `kn` MUST be set to the override value.
- Overrides MUST take precedence over `config/default.json`.
- Overrides MUST take precedence over `config/local.json`.

**MUST NOT statements:**

- A single `_` MUST NOT separate segments.
- The document MUST NOT be silently restructured.
- A variable whose encoded name does not start with the prefix MUST NOT be
  treated as an override.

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
temporary config directory ([REQ-CFG-0003](REQ-CFG-0003.md)), and do not set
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
