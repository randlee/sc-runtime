# Requirement: `Loader` runs on the layered engine, unchanged

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0008: `Loader` runs on the layered engine, unchanged

**Status:** Active  

### Requirement Statement

Definitions: `Loader::load` is the load function of the `Loader` type of the
`sc-config` crate (`crates/sc-config`). `Layers` is the stack type of the
layered engine of [REQ-CFG-0005](REQ-CFG-0005.md): sources are pushed onto a
`Layers` and resolved lowest first. `Loader::load` runs on `Layers` when
`Loader` is a stack built on the layered engine and `Loader::load` uses no
other load pipeline. [REQ-CFG-0001](REQ-CFG-0001.md) states how `load`
merges `default.json` and `local.json`,
[REQ-CFG-0002](REQ-CFG-0002.md) states the environment overrides,
[REQ-CFG-0003](REQ-CFG-0003.md) states the explicit config directory and
environment that `Loader` takes, and [REQ-CFG-0004](REQ-CFG-0004.md) states
the `ConfigError` variant for each load failure.

**MUST statements:**

- `Loader::load` MUST run on `Layers` ([REQ-CFG-0005](REQ-CFG-0005.md)).
- `Loader::load` MUST behave as [REQ-CFG-0001](REQ-CFG-0001.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0002](REQ-CFG-0002.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0003](REQ-CFG-0003.md) states.
- `Loader::load` MUST behave as [REQ-CFG-0004](REQ-CFG-0004.md) states.

### Rationale

Running `Loader` on the engine leaves one pipeline.

### Success Criteria

1. Every existing test in `crates/sc-config/tests` passes without edits.
