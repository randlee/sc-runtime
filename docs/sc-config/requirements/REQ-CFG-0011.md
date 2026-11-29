# Requirement: `FileSource` picks the parser by extension

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0011: `FileSource` picks the parser by extension

**Status:** Active  

### Requirement Statement

This item covers how `FileSource` ([REQ-CFG-0006](REQ-CFG-0006.md)) and
`StandardLayers` ([REQ-CFG-0010](REQ-CFG-0010.md)) handle file formats.

Definitions: `FileSource` is the file source of REQ-CFG-0006,
`StandardLayers` is the standard stack of REQ-CFG-0010, and a slot is one
of the slots of `StandardLayers`. JSON, YAML and TOML are the three file
formats, and the format of a file is the one of the three that its parser
reads. A parser is a function that turns the content of a file into one
`serde_json::Value`, the JSON value type of the `serde_json` crate;
`serde_json`, `serde-saphyr` and `toml` are the crates whose parsers read
JSON, YAML and TOML. `yaml` and `toml` are cargo features of the
`sc-config` crate; a feature is enabled when `sc-config` is built with it,
a build is one compilation of `sc-config` with a set of features, and the
default build enables neither feature. A gated extension is `.yaml` or
`.yml`, whose feature is `yaml`, or `.toml`, whose feature is `toml`. The
enabled extensions are `.json` always, `.yaml` and `.yml` with `yaml`,
`.toml` with `toml`. A stem is a file name without its extension, and the
stems `StandardLayers` looks for are `<product>` and `<product>.local`
(the `<product>.<ext>` and `<product>.local.<ext>` file rule of
REQ-CFG-0010). The absent-file check is the `FileSource` check
that the file exists, which `.optional()` turns from an error into reading
nothing (REQ-CFG-0006). Byte order is the order of the paths sorted by
comparing their bytes. A UTF-8 byte-order mark is the three bytes that
encode the character U+FEFF in UTF-8. `Parse` is the error
`ConfigError::Parse { path, line, column, message }` of REQ-CFG-0004.
`load` is the function `sc_config::load` and `Loader` is the loader type
of `sc-config` (REQ-CFG-0001); JSON-only means reading
`config/default.json` and `config/local.json` and no file of another
format. The internal table is one table inside the `sc-config` crate with
one row per extension, each row holding the extension, the feature, and the
parser function returning `serde_json::Value`. `FileSource` dispatch is
the step in which `FileSource` picks the parser, the `StandardLayers` probe
list is the list of extensions `StandardLayers` looks for each stem with,
and the `UnsupportedFormat` text is the message of
`ConfigError::UnsupportedFormat`. Merge is `merge` of REQ-CFG-0001,
`accepts` is `FileSource::accepts` of REQ-CFG-0006, provenance is the
per-leaf provenance of REQ-CFG-0007 and deserialisation is
`Resolved::deserialize::<T>()` of REQ-CFG-0005; none of them sees the
format when each receives only the `serde_json::Value` a parser produced.

**MUST statements:**

- The extension of the path MUST pick the parser.
- The extension of the path MUST be compared ASCII case-insensitively.
- A `.json` path MUST use `serde_json`.
- When the `yaml` feature is enabled, a `.yaml` path MUST use
  `serde-saphyr`.
- When the `yaml` feature is enabled, a `.yml` path MUST use
  `serde-saphyr`.
- When the `toml` feature is enabled, a `.toml` path MUST use `toml`.
- Every parser MUST produce one `serde_json::Value`.
- A path with a gated extension whose feature is not enabled MUST return
  `ConfigError::UnsupportedFormat { path, extension, feature }`.
- A `ConfigError::UnsupportedFormat { path, extension, feature }` MUST name
  the feature to enable.
- The check for a feature that is not enabled MUST come before the
  absent-file check.
- A path with an extension other than `.json`, `.yaml`, `.yml` and `.toml`
  MUST be read as JSON.
- A path with no extension MUST be read as JSON.
- `StandardLayers` MUST look for each stem with every enabled extension.
- When no file exists for a stem, the slot MUST read nothing for that stem.
- When one file exists for a stem, `StandardLayers` MUST read that file.
- When two or more files for a stem exist in one folder, `StandardLayers`
  MUST return `ConfigError::AmbiguousFile { paths }`.
- `paths` of `ConfigError::AmbiguousFile { paths }` MUST list every path
  found for the stem in the folder.
- `paths` of `ConfigError::AmbiguousFile { paths }` MUST be in byte order.
- A UTF-8 byte-order mark at the start of a YAML or TOML file MUST be
  accepted.
- Other non-UTF-8 content in a YAML or TOML file MUST return `Parse`, as
  non-UTF-8 content in a JSON file does.
- `load` MUST stay JSON-only ([REQ-CFG-0001](REQ-CFG-0001.md)), whatever
  features are enabled.
- `Loader` MUST stay JSON-only ([REQ-CFG-0001](REQ-CFG-0001.md)), whatever
  features are enabled.
- The `sc-config` crate MUST hold the internal table.
- The internal table MUST be the only place in the `sc-config` crate where
  a format is named.
- `FileSource` dispatch MUST read the internal table.
- The `StandardLayers` probe list MUST read the internal table.
- The `UnsupportedFormat` text MUST read the internal table.
- `ConfigError::AmbiguousFile` MUST exist in every build, whatever features
  are enabled.
- `ConfigError::UnsupportedFormat` MUST exist in every build, whatever
  features are enabled.

**MUST NOT statements:**

- Merge MUST NOT see the format
  ([ADR-CFG-0002](../adr/ADR-CFG-0002.md)).
- `accepts` MUST NOT see the format
  ([ADR-CFG-0002](../adr/ADR-CFG-0002.md)).
- Provenance MUST NOT see the format
  ([ADR-CFG-0002](../adr/ADR-CFG-0002.md)).
- Deserialisation MUST NOT see the format
  ([ADR-CFG-0002](../adr/ADR-CFG-0002.md)).
- A file whose extension is not an enabled extension MUST NOT be looked
  for.
- The internal table MUST NOT be public.

### Rationale

Checking for a feature that is not enabled before the absent-file check
means `.optional()` does not hide the check. Not looking for a file whose
extension is not enabled means a default build behaves exactly as before.
Because `FileSource` dispatch, the `StandardLayers` probe list and the
`UnsupportedFormat` text all read the internal table, adding a format is a
one-row change.

Reading a path with an unknown extension as JSON (the read-as-JSON rule of this
record) breaks no
existing caller: the only consumer outside this crate, sc-agent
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
