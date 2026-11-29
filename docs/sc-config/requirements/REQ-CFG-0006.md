# Requirement: Built-in file, environment and value sources

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0006: Built-in file, environment and value sources

**Status:** Active  

### Requirement Statement

Definitions: `sc-config` is the crate in `crates/sc-config`. A source is a
type that implements the `LayerSource` trait of
[REQ-CFG-0005](REQ-CFG-0005.md); the `load` function of a source returns a
layer, an error or `Ok(None)`, and `Ok(None)` means the source is absent and
contributes nothing. A source contributes a value when its `load` returns a
layer that holds the value. `base` is the value accumulated from the layers
below a source. `FileSource`, `EnvSource` and `ValueSource` are the three
source types that `sc-config` ships. `ConfigError` is the error enum of
`sc-config` ([REQ-CFG-0004](REQ-CFG-0004.md)); `ConfigError::Read`,
`ConfigError::MissingDefault { path }` and
`ConfigError::UnknownKey { path, key }` are variants of `ConfigError`, and
`CFG.OVERRIDE` is the stable code of the variant `ConfigError::Override`.
A key path is a list of string segments. A leaf is a scalar, an array,
`null` or an empty object inside a value. `.optional()` and `.accepts(paths)`
are methods of `FileSource`; `.accepts(paths)` limits the file to the given
key paths, which are the accepted paths. A leaf is inside an accepted path
when the leaf's path equals the accepted path or lies under the accepted
path; a leaf that is inside no accepted path is outside the given key paths.
The prefix and the environment list are the two arguments of
`EnvSource::new(prefix: impl Into<String>, environment)`; the environment
list is the explicit `Vec<(OsString, OsString)>` of variable names and
values. A prefixed variable is a variable in the environment list whose name
starts with the prefix. `.alias(variable, path)` is a method of `EnvSource`,
and an alias is a variable named in a call of `.alias(variable, path)`. The
process environment is the set of environment variables of the running
process. An override is one variable that `EnvSource` applies to `base`, and
the overridden path is the key path of that variable. A path is replaced
whole when the existing value at the path is replaced by the override value,
whatever the type of the existing value. The splitting rule, the
value-parsing rule, the application order and the override errors are those
of [REQ-CFG-0002](REQ-CFG-0002.md), from the split of the name after the
prefix onward: the splitting of the
variable name on `__` into a key path, the parsing of the value as JSON or
as a string, the order in which variables are applied and the errors
returned. The JSON rules of a record are the parsing and error rules that the record
states for a `.json` file. Command lines are the command-line flags given to
the program of a consumer; the consumer parses them and passes the result
to `ValueSource`. Provenance is the report of which source set each leaf
([REQ-CFG-0007](REQ-CFG-0007.md)); an environment leaf names its variable.

This item covers the three sources `sc-config` ships: `FileSource`,
`EnvSource` and `ValueSource`. Each implements
`LayerSource` ([REQ-CFG-0005](REQ-CFG-0005.md)).

`Loader` passes `app.env_prefix()` as the `EnvSource` prefix, so the
behaviour of `Loader` is unchanged.

**MUST statements:**

- `FileSource::new(path)` MUST read one file.
- `FileSource::new(path)` MUST parse the file by the extension of the file,
  as [REQ-CFG-0011](REQ-CFG-0011.md) states.
- For a `.json` file, `FileSource` MUST keep the JSON rules of
  [REQ-CFG-0001](REQ-CFG-0001.md).
- For a `.json` file, `FileSource` MUST keep the JSON rules of
  [REQ-CFG-0004](REQ-CFG-0004.md).
- When the path of a `FileSource` exists but is not a regular file, the
  `FileSource` MUST return `ConfigError::Read`.
- When `.optional()` was not called on a `FileSource` and the file is
  absent, the `FileSource` MUST return
  `ConfigError::MissingDefault { path }`.
- When `.optional()` was called on a `FileSource` and the file is absent,
  the `FileSource` MUST return `Ok(None)`.
- When `.accepts(paths)` was called on a `FileSource` and the file holds a
  leaf outside the given key paths, the `FileSource` MUST return
  `ConfigError::UnknownKey { path, key }`.
- When `.accepts` was not called on a `FileSource`, the `FileSource` MUST
  allow every key.
- `EnvSource::new(prefix: impl Into<String>, environment)` MUST take the
  prefix exactly as the consumer gives it (for example `DECIDR_` or
  `MY_APP__`).
- `EnvSource` MUST match the prefix literally against each variable name in
  the environment list.
- `EnvSource` MUST turn the rest of the name of a prefixed variable into a
  key path exactly as the splitting rule states.
- `EnvSource` MUST parse the value of a prefixed variable exactly as the
  value-parsing rule states.
- `EnvSource` MUST apply prefixed variables in the application order.
- `EnvSource` MUST return each of the override errors in the case that
  REQ-CFG-0002 states for that error.
- An empty `EnvSource` prefix MUST match every variable.
- `.alias(variable, path)` on an `EnvSource` MUST map one exact variable
  name to a key path.
- `EnvSource` MUST parse the value of an alias exactly as the value-parsing
  rule states.
- `EnvSource` MUST apply every alias after every prefixed variable.
- `EnvSource` MUST apply aliases in ascending byte order of the variable
  name.
- When an override passes through a non-object in `base`, `EnvSource` MUST
  fail with `CFG.OVERRIDE`, as in REQ-CFG-0002.
- `EnvSource` MUST replace each overridden path whole.
- Provenance MUST report each overridden path under the variable of the
  override.
- `ValueSource::new(source, value)` MUST contribute a caller-built
  `serde_json::Value`.

**MUST NOT statements:**

- `EnvSource` MUST NOT read the process environment.
- `sc-config` MUST NOT parse command lines.

### Rationale

These are the sources the template and sc-agent use. An environment value
and a file value for the same setting reach `T` the same way, through the
one merged value. YAML and TOML are built-in behind the `yaml` and `toml`
features ([REQ-CFG-0011](REQ-CFG-0011.md)); other formats and naming schemes
are a consumer's own `LayerSource`. `accepts` is sc-agent's per-file key
set (REQ-SAG-0019).

`ValueSource` is for defaults and parsed command-line flags.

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
