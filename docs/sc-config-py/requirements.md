# `sc-config-py` Requirements

**ID Range:** REQ-CFGPY-0001 through REQ-CFGPY-0002; NFR-CFGPY-0001. Decisions: [ADR-CFGPY-0001](adr/ADR-CFGPY-0001.md)  
**Status:** Draft  
**Created:** 2026-11-28  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

Requirements for `crates/sc-config-py`, the PyO3 binding that ships
`sc-config` to Python as the `sc-config` wheel (import name `sc_config`).
The Rust behaviour it exposes is specified in
[`../sc-config/requirements.md`](../sc-config/requirements.md). Entries follow
the same templates and status rules as that document: only **Status: Active**
ids are binding.

## Purpose

Python tools on sc-runtime and sc-agent (plan-anchor, judge-jev) load their
`.sc/` settings through `sc-config`, getting layering, environment overrides,
provenance and coded errors without PyYAML or a tool-specific loader
(GitHub #165).

## ID Ranges

| Range | Area | Status |
|---|---|---|
| REQ-CFGPY-0001 through REQ-CFGPY-0002 | Requirements | Active |
| NFR-CFGPY-0001 | Non-functional: wheel tags and platforms | Active |

---

- [REQ-CFGPY-0001](requirements/REQ-CFGPY-0001.md): Every function returns a result value, as Rust returns `Result<T, ConfigError>`
- [REQ-CFGPY-0002](requirements/REQ-CFGPY-0002.md): The error value is the Rust error's own code and text
- [NFR-CFGPY-0001](requirements/NFR-CFGPY-0001.md): Wheel tags and platforms
