# `sc-config` Requirements

**ID Range:** REQ-CFG-0001 through REQ-CFG-0012; NFR-CFG-0001 through NFR-CFG-0003  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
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
| REQ-CFG-0005 through REQ-CFG-0009 | Requirements: layered engine ([ADR-CFG-0004](adr/ADR-CFG-0004.md)) | Active |
| REQ-CFG-0010 | Requirements: standard layer order ([ADR-CFG-0005](adr/ADR-CFG-0005.md)) | Active |
| REQ-CFG-0011 through REQ-CFG-0012 | Requirements: YAML and TOML file formats (phase e) | Active |
| NFR-CFG-0001 through NFR-CFG-0003 | Non-functional requirements | Active |

---

- [REQ-CFG-0001](requirements/REQ-CFG-0001.md): `load` merges `default.json` and `local.json`
- [REQ-CFG-0002](requirements/REQ-CFG-0002.md): Environment overrides named `APP__KEY__KEY`
- [REQ-CFG-0003](requirements/REQ-CFG-0003.md): `Loader` takes explicit config directory and environment
- [REQ-CFG-0004](requirements/REQ-CFG-0004.md): `ConfigError` variants name the file or variable at fault
- [REQ-CFG-0005](requirements/REQ-CFG-0005.md): One layered engine over caller-supplied sources
- [REQ-CFG-0006](requirements/REQ-CFG-0006.md): Built-in file, environment and value sources
- [REQ-CFG-0007](requirements/REQ-CFG-0007.md): Per-leaf provenance
- [REQ-CFG-0008](requirements/REQ-CFG-0008.md): `Loader` runs on the layered engine, unchanged
- [REQ-CFG-0009](requirements/REQ-CFG-0009.md): New `ConfigError` variants
- [REQ-CFG-0010](requirements/REQ-CFG-0010.md): `StandardLayers` enforces one layer order
- [REQ-CFG-0011](requirements/REQ-CFG-0011.md): `FileSource` picks the parser by extension
- [REQ-CFG-0012](requirements/REQ-CFG-0012.md): YAML and TOML input limits and typed errors
- [NFR-CFG-0001](requirements/NFR-CFG-0001.md): Public API returns `Result<T, ConfigError>`; no panics
- [NFR-CFG-0002](requirements/NFR-CFG-0002.md): `sc-config` depends on `serde` and `serde_json`, plus two optional format crates
- [NFR-CFG-0003](requirements/NFR-CFG-0003.md): `sc-config` API is synchronous in v0.1
