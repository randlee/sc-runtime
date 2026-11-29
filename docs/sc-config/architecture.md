# `sc-config` Architecture

**ID Range:** ADR-CFG-0001 through ADR-CFG-0005  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Crate-level architecture and ADRs for `sc-config`. Repo-level architecture is in
[`../architecture.md`](../architecture.md); this crate's requirements are in
[`requirements.md`](requirements.md); its boundary manifest is
`boundaries/sc-config/`. ADRs follow
the shared SC requirement and ADR templates. Only ADRs with **Status: Active**
are binding; an Active ADR changes only through a later ADR that names it. An
ADR with **Status: Proposed** binds nothing, is not cited as governing by any
sprint plan, and is not enforced by `arch-qa` until a later change makes it
Active.

## Role

A leaf crate. It reads files and an environment source and returns the caller's
type, or a typed error. It knows nothing about daemons, transport, envelopes or
observability, and nothing in this workspace is a dependency of it.

## Public surface

| Item | Purpose |
|---|---|
| `AppName` | validated configuration identity; `new` / `TryFrom<&str>` rejects with `APP.INVALID_NAME`. `env_prefix` upper-cases ASCII letters and maps both `-` and `_` to `_`, then appends `__`, so `my-app` and `my_app` share `MY_APP__` |
| `load::<T>(app: AppName) -> Result<T, ConfigError>` | convenience: `./config` and the process environment |
| `Loader::new(app, config_dir, environment) -> Loader` | stores an `AppName`, a `PathBuf`, and `Vec<(OsString, OsString)>` |
| `Loader::load::<T>() -> Result<T, ConfigError>` | same merge as `load`, using only those inputs |
| `ConfigError` | typed error enum; inventory below and [REQ-CFG-0004](requirements/REQ-CFG-0004.md) |

Added by [ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names)
and [ADR-CFG-0005](#adr-cfg-0005-products-use-one-standard-layer-order): `Layers`, `Resolved`, the `LayerSource` trait and `Layer`;
`FileSource`, `EnvSource`, `ValueSource`; `Source`, `SourceKind`,
`ResolvedRow`; `StandardLayers`, `StandardContext`, `Slot`. `ConfigError`
is `#[non_exhaustive]` and also has `UnknownKey`, `SourceFailed`,
`AmbiguousFile` and `UnsupportedFormat` ([REQ-CFG-0009](requirements/REQ-CFG-0009.md)).

## How loading works

This is `Loader`'s behaviour. Its rules are owned by
[REQ-CFG-0001](requirements/REQ-CFG-0001.md) (files and `merge`) and
[REQ-CFG-0002](requirements/REQ-CFG-0002.md) (environment); the steps below summarise
them. The same steps run as `Loader`'s preset stack on the layered engine
([ADR-CFG-0004](#adr-cfg-0004-one-layered-engine-consumers-extend-it-with-sources-and-names),
[REQ-CFG-0008](requirements/REQ-CFG-0008.md)).

1. Read `default.json` into a `serde_json::Value` (required).
2. Read `local.json` if present and merge it over the first value.
3. Keep environment entries whose encoded name starts with
   `AppName::env_prefix`. That prefix upper-cases ASCII letters and maps
   both `-` and `_` to `_`. Apply matching entries in ascending encoded-byte
   order of the variable name. Split the
   rest on `__` into a key path, parse the value as JSON or fall back to a
   string, and set it at that path. A longer name that extends a shorter one
   wins. An empty segment, or a path through a non-object, is
   `CFG.OVERRIDE`. A prefix match that is not Unicode is `CFG.NON_UNICODE`.
4. Deserialise the merged value into `T` once.

---

- [ADR-CFG-0001](adr/ADR-CFG-0001.md): `sc-config` returns `ConfigError` values and never panics
- [ADR-CFG-0002](adr/ADR-CFG-0002.md): Merge layers as `serde_json::Value`, deserialise once
- [ADR-CFG-0003](adr/ADR-CFG-0003.md): `sc-config` is synchronous; two dependencies plus two optional format crates
- [ADR-CFG-0004](adr/ADR-CFG-0004.md): One layered engine; consumers extend it with sources and names
- [ADR-CFG-0005](adr/ADR-CFG-0005.md): Products use one standard layer order
