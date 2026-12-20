# Requirement: Boundary manifests exist for every crate and record its facade and edges

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RUN-0381: Boundary manifests exist for every crate and record its facade and edges

**Status:** Active  

### Requirement Statement

Split from [REQ-RUN-0005](../../requirements.md) on 2026-12-19 (phase-j, run-phase-j.56); REQ-RUN-0005 keeps the edge table the manifests encode. This requirement is decided in this document; the sc-runtime design does not state it.

A boundary manifest is one or more TOML files under `boundaries/<crate>/` at the repository root, in the format read by the `sc-lint-boundary` tool. The manifest file name is `boundaries/<crate>/<crate>.toml`. The manifest format, as observed in the sc-lint repository, is TOML with these keys: `boundary_id`, `owner_package`, a `[public]` table with `facade`, an `[implementation]` table, a `[composition]` table with `roots`, a `[dependencies]` table with `allowed_dependents`, `allowed_dependencies` and `forbidden_edges` (each forbidden edge a string of the form `"a -> b"`), and a `[references]` table. A crate's dependency rules are its allowed dependents, allowed dependencies and forbidden edges, held in the `allowed_dependents`, `allowed_dependencies` and `forbidden_edges` keys.

**MUST statements:**

- For each workspace member in the table of [REQ-RUN-0001](../../requirements.md), the repository MUST contain a boundary manifest.
- Each manifest MUST record the crate's public facade (the items it exports) in `[public] facade`.
- Each manifest MUST record the crate's dependency rules in its `[dependencies]` table.

### Rationale

The manifests tell sprint planning which crates can be built in parallel without touching each other, and they are the input `sc-lint-boundary` checks on every lint run.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each workspace member in the table of REQ-RUN-0001, `boundaries/<crate>/` exists and contains at least one `.toml` file.
- [ ] Inspect each manifest: `[public] facade` lists the crate's exported items, and `[dependencies]` holds `allowed_dependents`, `allowed_dependencies` and `forbidden_edges`.

### Dependencies

**Related:**

- REQ-RUN-0005
- REQ-RUN-0383
