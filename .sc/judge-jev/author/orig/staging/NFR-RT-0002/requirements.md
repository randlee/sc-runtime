# Requirement: No `sqlx` and no `sc-observability` in the `sc-runtime` dependency tree

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RT-0002: No `sqlx` and no `sc-observability` in the `sc-runtime` dependency tree

**Status:** Active  

### Requirement Statement

The only observability-related crate permitted in the dependency tree of
sc-runtime is `sc-observability-types`. It is a direct dependency used only
for the injected canonical logger contract; the full runtime and OTel
exporter remain forbidden. The direct-depth cargo tree must contain the types
crate and no full-runtime line.

`sqlx`, `sc-observability`, and `sc-observability-otlp` are not workspace
members. sc-lint 0.8.0 rejects a forbidden edge whose target is absent, so
those names are not `forbidden_edges` entries. `cargo tree` enforces them.
The repo-level owner of the forbidden edges of all workspace library crates is
[REQ-RUN-0005](../../../requirements.md).

That sc-runtime does not initialise logging and does not re-export either
observability crate is owned by [NFR-RT-0005](../NFR-RT-0005/requirements.md).
That it does not load configuration is owned by
[NFR-RT-0006](../NFR-RT-0006/requirements.md).

**MUST NOT statements:**

- sc-runtime MUST NOT depend, directly or transitively, on any crate whose name is `sqlx` or begins with `sqlx-`.
- sc-runtime MUST NOT depend on `sc-observability`, directly or transitively.
- sc-runtime MUST NOT depend on `sc-observability-otlp`, directly or transitively.

### Rationale

Stores are project-owned code, one crate per database backend, so sqlx
belongs there ([ADR-RUN-0301](../../../architecture.md)). Observability is
initialised directly by the project's `main.rs` with plain values, so that
neither this crate nor `sc-config` becomes unusable without it
([ADR-RUN-0004](../../../architecture.md)).

### Success Criteria

1. `cargo tree -p sc-runtime -e normal --prefix none` prints no line
   beginning with `sqlx ` (the name then a space), no line beginning with
   `sqlx-`, no line beginning with `sc-observability ` and no line beginning
   with `sc-observability-otlp `. A line beginning with
   `sc-observability-types ` is allowed.
2. The boundary manifest under `boundaries/sc-runtime/` lists
   `sc-runtime -> sc-config` under `[dependencies] forbidden_edges`. It does
   not list `sqlx`, `sc-observability`, `sc-observability-otlp`, or
   `sc-observability-types`, because sc-lint 0.8.0 rejects a forbidden edge
   whose target is not a workspace member. `just lint` (which runs
   `sc-lint lint sc-boundary`) is clean. Criterion 1 is the `cargo tree` check
   for `sqlx` and the forbidden logging-runtime crates.

---
