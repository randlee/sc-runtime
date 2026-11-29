# Requirement: Per-leaf provenance

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0007: Per-leaf provenance

**Status:** Active  

### Requirement Statement

Definitions: `Source { kind, name }` is the struct that names the source of
a leaf: `kind` is the `SourceKind` of the source and `name` is the name of
the source. `SourceKind { File, Env, Flag, Default, Custom(String) }` is the
enum of the kinds of source. Public means exported from the `sc-config`
crate (`crates/sc-config`). `#[non_exhaustive]` is the Rust attribute that
lets a later version add a field or a variant without breaking callers.
`Clone`, `Eq` and `Display` are the Rust standard-library traits
`std::clone::Clone`, `std::cmp::Eq` and `std::fmt::Display`. `Serialize` is
the trait `serde::Serialize`. The `Source` constructors are the functions
`Source::file`, `env`, `flag`, `default` and `custom`.

This item covers the provenance in `Resolved`
([REQ-CFG-0005](REQ-CFG-0005.md)).

1. A consumer's own kind uses `Custom`.
2. A leaf is a scalar, an array, `null` or an empty object of the merged
   value.
3. `Resolved::rows()` returns every leaf as
   `ResolvedRow { path, source, value }` (`Serialize`,
   `#[non_exhaustive]`), sorted by path:
   `path` is the leaf's segments, `source` the source of the highest layer
   that set it (an environment leaf names its variable) and `value` the
   JSON value. A leaf replaced by a higher layer has no row.

**MUST statements:**

- `Source { kind, name }` MUST be public.
- `Source` MUST carry the attribute `#[non_exhaustive]`.
- `Source` MUST implement `Clone`.
- `Source` MUST implement `Eq`.
- `Source` MUST implement `Display`.
- `Source` MUST implement `Serialize`.
- `Source` MUST be built with the `Source` constructors.
- `SourceKind { File, Env, Flag, Default, Custom(String) }` MUST be public.
- `SourceKind` MUST carry the attribute `#[non_exhaustive]`.
- `SourceKind` MUST implement `Clone`.
- `SourceKind` MUST implement `Eq`.
- `SourceKind` MUST implement `Display`.
- `SourceKind` MUST implement `Serialize`.

### Rationale

sc-agent's `config show` needs to say where each setting came from.

### Success Criteria

1. Stack `[file {"a":{"b":1,"c":2}}, env MY_APP__A__B=3]` gives rows
   `a.b` from `MY_APP__A__B` with `3` and `a.c` from the file with `2`.
2. Stack `[{"a":{"b":1}}, {"a":5}]` gives a row for `a` and none for `a.b`.
3. A source with `Source::custom("keychain", "login")` is reported as such.
4. `serde_json::to_value(rows)` succeeds.
