# Requirement: New `ConfigError` variants

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0009: New `ConfigError` variants

**Status:** Active  

### Requirement Statement

Definitions: `sc-config` is the crate in `crates/sc-config`, and "the crate"
means `sc-config`. `ConfigError` is the public error enum of `sc-config`
([REQ-CFG-0004](REQ-CFG-0004.md)), and a variant is one case of that enum.
`#[non_exhaustive]` is the Rust attribute that lets a later version add a
variant without breaking callers. The ADR-CFG-0001 inventory is the error
inventory in [ADR-CFG-0001](../adr/ADR-CFG-0001.md): one row per
`ConfigError` variant, with the stable code of the variant and the recovery
steps for the variant. A stable code is the code string of a variant, as in
the Code column of the new-variant table. `Display` is the text that the
`std::fmt::Display` implementation of `ConfigError` writes. `LayerSource` is
the public trait of [REQ-CFG-0005](REQ-CFG-0005.md) that a consumer
implements to supply a source of its own. `SourceFailed`, `AmbiguousFile`,
`UnsupportedFormat` and `UnknownKey` are the variants in the new-variant
table, and `MissingDefault` is a variant of REQ-CFG-0004. REQ-CFG-0004
failure 1 is the failure that a required file does not exist. The new
variants are the four variants listed in the new-variant table. A stem is a
file name without its extension; REQ-CFG-0011 item 5 states how
`StandardLayers` looks for each stem with every enabled extension, and a
folder is a directory that `StandardLayers` looks in.

The new-variant table:

| Variant | Code |
|---|---|
| `UnknownKey { path, key }` | `CFG.UNKNOWN_KEY` |
| `SourceFailed { origin: Source, message }` | `CFG.SOURCE` |
| `AmbiguousFile { paths }` | `CFG.AMBIGUOUS_FILE` |
| `UnsupportedFormat { path, extension, feature }` | `CFG.UNSUPPORTED_FORMAT` |

**MUST statements:**

- `ConfigError` MUST be the only error type of `sc-config`.
- `ConfigError` MUST carry the attribute `#[non_exhaustive]`.
- In addition to the variants of [REQ-CFG-0004](REQ-CFG-0004.md),
  `ConfigError` MUST have the new variants.
- Each variant in the new-variant table MUST have a stable code in the
  ADR-CFG-0001 inventory.
- Each variant in the new-variant table MUST have a recovery step in the
  ADR-CFG-0001 inventory.
- Each variant in the new-variant table MUST have a `Display` that names
  the path, key or source the variant carries.
- When the `LayerSource` of a consumer fails, the `LayerSource` MUST report
  the failure as `SourceFailed`.
- When two or more files of one stem exist in one folder, `AmbiguousFile`
  MUST be returned, as [REQ-CFG-0011](REQ-CFG-0011.md) item 5 states.
- When the feature for a `.yaml`, `.yml` or `.toml` path is not enabled,
  `UnsupportedFormat` MUST be returned, as REQ-CFG-0011 item 3 states.
- The variants of REQ-CFG-0004 MUST be unchanged.
- The fields of the variants of REQ-CFG-0004 MUST be unchanged.
- `MissingDefault` MUST be returned for any absent required file
  (REQ-CFG-0004 failure 1).

### Rationale

One error type keeps the actionable-error contract of REQ-CFG-0004 for the
new paths. `#[non_exhaustive]` lets the next variant land without breaking
callers.

### Success Criteria

1. Each new variant is triggered by a test that asserts its `code()` and
   that its `Display` names the carried path, key or source.
2. A test outside the crate matches `ConfigError` with a wildcard arm.
