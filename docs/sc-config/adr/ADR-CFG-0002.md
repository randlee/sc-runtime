# Architecture Decision: Merge layers as `serde_json::Value`, deserialise once

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## ADR-CFG-0002: Merge layers as `serde_json::Value`, deserialise once

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

`sc-config` (`crates/sc-config`) builds one configuration from three layers,
lowest precedence first: `config/default.json` (checked in),
`config/local.json` (gitignored, optional), and environment variables. The
result must be the caller's own serde type, for example a generated project's
`AppConfig` struct. The design fixes the layers and the JSON format. It does
not say how layers are combined, and it states no naming scheme for the
environment variables. The naming scheme `<APP>__<KEY>__<KEY>` is decided in
this document ([REQ-CFG-0002](../requirements/REQ-CFG-0002.md)).

Layering can be done in two places. It can be done on typed structs: each
layer is deserialised into a "partial" version of the caller's type in which
every field is `Option`, and the partials are merged field by field. Or it can
be done on untyped JSON before any typed deserialisation happens.

The problem is that the typed route forces every project to write and
maintain a second, parallel struct for each config struct, or forces this
crate to ship a derive macro to generate one.

### Decision

1. Each file is parsed into a `serde_json::Value`.
2. The `local.json` value is merged over the `default.json` value as untyped
   JSON: two objects merge key by key, recursively; in every other case the
   upper layer's value replaces the lower layer's value, arrays and `null`
   included ([REQ-CFG-0001](../requirements/REQ-CFG-0001.md)).
3. Each environment override is applied to the same `serde_json::Value`: the
   variable name gives a key path, the variable's value is parsed as JSON or
   else taken as a string, and it is set at that path
   ([REQ-CFG-0002](../requirements/REQ-CFG-0002.md)).
4. The final `serde_json::Value` is deserialised into the caller's
   `T: serde::de::DeserializeOwned` exactly once, with
   `serde_json::from_value`. No layer is deserialised into `T` on its own.
5. `sc-config` defines no schema, no partial-struct trait and no derive macro.
6. JSON is always available. YAML and TOML are parsed only when the optional
   features `yaml` and `toml` are enabled
   ([REQ-CFG-0011](../requirements/REQ-CFG-0011.md), [REQ-CFG-0012](../requirements/REQ-CFG-0012.md)). Every
   format is converted to one `serde_json::Value` before merging, so the
   decisions above apply to every format unchanged. Each format is one module that
   turns file text into a `serde_json::Value` or a `Parse` error, so adding
   a format changes no merge code.
7. YAML text is read from the `serde-saphyr` event parser, and this crate
   types the scalars (owner decision, 2026-11-29). The library's own typed
   deserialiser turns an integer outside `i64` and `u64`, and an integer
   with a leading zero, into a float, which REQ-CFG-0012 forbids. The
   library is still used for parsing and for its budget.

### Rationale

The typed
route forces every project to write and maintain a second, parallel struct for
each config struct, or forces this crate to ship a derive macro to generate
one.

### Consequences

- A project's config type is one ordinary `#[derive(Deserialize)]` struct.
  Its serde attributes, `#[serde(default)]` values and any validation in its
  `Deserialize` implementation govern the result.
- `local.json` and the environment may hold any subset of keys, because no
  layer has to be a complete `T`.
- A type error surfaces once, at the end, against the merged document. The
  value's origin is no longer known at that point, so the error cannot name
  the one file at fault. The deserialisation variant of `ConfigError`
  therefore carries the list of files that were read and the names of the
  environment variables that were applied
  ([REQ-CFG-0004](../requirements/REQ-CFG-0004.md)).
- Syntax errors are still attributed exactly, because each file is parsed on
  its own before merging.
- The whole configuration is held in memory as a `serde_json::Value` during
  the load. Config files are small, so this is acceptable.

### Alternatives Considered

- Partial-struct merging: deserialise each layer into an all-`Option` copy of
  the caller's type and merge field by field. Rejected: every project would
  maintain a parallel struct per config struct, or this crate would need a
  proc-macro, which breaks the dependency limit
  ([NFR-CFG-0002](../requirements/NFR-CFG-0002.md)).
- A bespoke configuration language with its own layering syntax. Rejected: it
  is more code and a new format for users to learn, where JSON plus a merge
  function does the job.
- YAML and TOML parsers always compiled in. Rejected: a default build would
  then depend on more than `serde` and `serde_json`
  ([NFR-CFG-0002](../requirements/NFR-CFG-0002.md)).
- A separate format crate. Rejected: the owner decision of 2026-11-28 chose
  optional features on `sc-config` over a separate crate.

### Implementation

Enforced by: the `arch-qa` review agent (`.claude/agents/arch-qa.md`),
which checks every plan and code change touching `crates/sc-config` against
this decision: one `serde_json::from_value::<T>` call on the merged value, no
per-layer typed deserialisation, no partial-struct trait or macro, no parser
other than `serde_json`, `serde-saphyr` behind feature `yaml` and `toml`
behind feature `toml`, and no format-specific code in the merge. The merge
and override unit tests required by [REQ-CFG-0001](../requirements/REQ-CFG-0001.md) and
[REQ-CFG-0002](../requirements/REQ-CFG-0002.md), and the format tests required by
[REQ-CFG-0011](../requirements/REQ-CFG-0011.md) and [REQ-CFG-0012](../requirements/REQ-CFG-0012.md), check
the behaviour.

### Related Documents

Source: sc-runtime design, 2026-09-19 (JSON files with environment overrides); merge strategy and environment-variable naming scheme decided in this document

Amended by: [ADR-CFG-0004](ADR-CFG-0004.md), in its amendment decision, amends the Context and the environment-override decision of this record. The other decisions stay binding, and the Enforced-by check of one `serde_json::from_value::<T>` call applies to the single call in `Resolved::deserialize`.

- [REQ-CFG-0001](../requirements/REQ-CFG-0001.md): file layers and the `merge` rules
- [REQ-CFG-0002](../requirements/REQ-CFG-0002.md): environment-variable naming, value parsing
  and path rules
- [REQ-CFG-0004](../requirements/REQ-CFG-0004.md): the deserialisation error lists the
  contributing files and variables
- [REQ-CFG-0011](../requirements/REQ-CFG-0011.md), [REQ-CFG-0012](../requirements/REQ-CFG-0012.md): the
  YAML and TOML formats and their content rules
