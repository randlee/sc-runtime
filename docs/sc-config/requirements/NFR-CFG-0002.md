# Non-Functional Requirement: `sc-config` depends on `serde` and `serde_json`, plus two optional format crates

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## NFR-CFG-0002: `sc-config` depends on `serde` and `serde_json`, plus two optional format crates

**Status:** Active  

### Requirement Statement

Definitions: The allowed dependency entries are `serde`, `serde_json`, and
two optional entries: `serde-saphyr` (`optional = true`,
`default-features = false`, features `["deserialize"]`) and `toml`
(`optional = true`). The allowed feature entries are `default = []`,
`yaml = ["dep:serde-saphyr"]` and `toml = ["dep:toml"]`. `ConfigError` is
the public typed error enum of `sc-config`. Written by hand means that the
`std::fmt::Debug`, `std::fmt::Display` and `std::error::Error`
implementations of `ConfigError` use no derive macro from another crate.
`thiserror` and `anyhow` are error-helper crates. An optional dependency is
an entry of the `[dependencies]` table with `optional = true`. A
target-specific dependency table is any dependency table that is specific
to a target; a `[target.*.dependencies]` table is one.

This item binds `crates/sc-config/Cargo.toml`. It is the owner of the list of
third-party crates `sc-config` may depend on. The edges between the crates of
this workspace, the forbidden edges, and the boundary manifest under
`boundaries/sc-config/` that encodes them are owned by
[REQ-RUN-0005](../../requirements.md), which refers to this item for the
third-party list.

The forbidden edges of `sc-config` are `sc-observability`,
`sc-observability-otlp` (the OTel export crate of `sc-observability`),
`tokio`, `sc-transport`, `sc-command` and `sc-runtime`. The obligation,
and the `forbidden_edges` entries of the boundary manifest that
`sc-lint-boundary` checks, are stated in
[REQ-RUN-0005](../../requirements.md). This item adds only the `cargo tree`
check in criterion 3.

Decided in this document: `[dev-dependencies]` is empty. Tests create a private directory
under `std::env::temp_dir` and remove it when the test ends. No third test
crate is added.

**MUST statements:**

- The `[dependencies]` table of `crates/sc-config/Cargo.toml` MUST contain
  exactly the allowed dependency entries.
- The `[features]` table of `crates/sc-config/Cargo.toml` MUST contain
  exactly the allowed feature entries.
- The `ConfigError` type MUST be written by hand.

**MUST NOT statements:**

- `thiserror` MUST NOT be added to `crates/sc-config/Cargo.toml`.
- `anyhow` MUST NOT be added to `crates/sc-config/Cargo.toml`.
- `crates/sc-config/Cargo.toml` MUST NOT contain any optional dependency
  other than `serde-saphyr` and `toml`.
- `crates/sc-config/Cargo.toml` MUST NOT contain any target-specific
  dependency table.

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
   [REQ-RUN-0005](../../requirements.md).
5. `cargo tree -p sc-config -e normal --depth 1 --all-features` lists
   `serde`, `serde_json`, `serde-saphyr` and `toml` as the only direct
   dependencies.
