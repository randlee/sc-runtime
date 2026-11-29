# Architecture Decision: One layered engine; consumers extend it with sources and names

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-11-22  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## ADR-CFG-0004: One layered engine; consumers extend it with sources and names

**Status:** Active  
**Decision Date:** 2026-11-22  

### Context

ADR-CFG-0002 fixed three layers: `default.json`, `local.json` and the
environment.

The problem is that sc-agent needs more than those three layers (flags
above the environment, several files, aliased variables, per-file key sets
and per-leaf provenance), and PR #153 met that need with a second loader
whose per-layer decode into `T` the deserialise-once decision of
ADR-CFG-0002 forbids.

### Decision

1. `sc-config` has one layered engine: `Layers` over an ordered list of
   `LayerSource`s ([REQ-CFG-0005](../requirements/REQ-CFG-0005.md)). `Loader` and
   `StandardLayers` are stacks on it.
2. Consumers extend `sc-config` in two ways only: by implementing the
   public `LayerSource` trait, and by passing their own names (family,
   products, env prefix, aliases) when they build a stack. The built-in
   sources have only the options their consumers use (`optional`,
   `accepts`, `alias`): no format hook beyond the built-in `yaml` and
   `toml` features ([REQ-CFG-0011](../requirements/REQ-CFG-0011.md)), no size cap, no
   environment naming options ([REQ-CFG-0006](../requirements/REQ-CFG-0006.md)).
3. Layers fold as `serde_json::Value` with the one `merge`, and the result
   is deserialised into `T` once. An environment value and a file value for
   the same setting therefore reach `T` the same way.
4. `sc-config` never parses command lines; flags enter as a `ValueSource`.
   It stays synchronous ([NFR-CFG-0003](../requirements/NFR-CFG-0003.md)).
5. This ADR amends ADR-CFG-0002 and ADR-CFG-0001 as follows:
   - ADR-CFG-0002 Context: the layers are caller-defined; the three-layer
     stack is `Loader`'s ([REQ-CFG-0008](../requirements/REQ-CFG-0008.md)).
   - ADR-CFG-0002's environment-override decision: `EnvSource` applies the same override rules as
     a layer over the value below it. The result is identical.
   - ADR-CFG-0001's variant-set decision, its typed-fields decision and
     its inventory: `ConfigError` becomes
     `#[non_exhaustive]` and gains the variants of
     [REQ-CFG-0009](../requirements/REQ-CFG-0009.md); the typed-fields decision reads "the path, variable or
     source at fault". The variant-set decision and the
     `CFG.MISSING_DEFAULT` row read "a
     required file is absent" in place of "`default.json` is absent".
6. New public enums, and new public structs with public fields, are
   `#[non_exhaustive]`, so a later field or variant does not break callers.

### Rationale

sc-agent needs more: flags above the environment, several
files, aliased variables, per-file key sets and per-leaf provenance. PR #153
met that with a second loader that had a closed source enum, a fixed
precedence, a separate error type without codes and a per-layer decode into
`T`, which the deserialise-once decision of ADR-CFG-0002 forbids.

### Consequences

- sc-agent builds its stack with `StandardLayers`
  ([ADR-CFG-0005](ADR-CFG-0005.md)); PR #153 is reworked onto this design.
  sc-agent 0.3.x keeps building from tag `sc-config-pin-0.3` until a
  release carries it.
- The cost falls on callers that match `ConfigError` exhaustively: they
  add a wildcard arm. Variant literals still compile. One minor-version
  bump of the pre-1.0 crate.
- A type error is still reported against the merged value. `resolve()`
  then `rows()` shows which source set the failing key.

### Alternatives Considered

- Merge PR #153 and generalise later. Rejected: its public types are
  exhaustive, so each later change breaks callers.
- Options on the built-in sources (formats beyond the `yaml` and `toml`
  features, size cap, env separator and key case). Rejected: no consumer
  needs them, and each one is
  specification, code and error handling. A consumer that does need one
  writes a `LayerSource`.
- Per-layer typed validation. Rejected by the deserialise-once decision of
  ADR-CFG-0002; provenance
  attributes errors instead.

### Implementation

Enforced by: the success criteria of
[REQ-CFG-0005](../requirements/REQ-CFG-0005.md) through [REQ-CFG-0009](../requirements/REQ-CFG-0009.md), run
by `cargo test -p sc-config`, and
`arch-qa` review for a second load pipeline, a second error type, or a
new public enum or field-bearing struct without `#[non_exhaustive]`.

### Related Documents

Source: extensibility review of PR #153 (`sc-config` `layers`, sc-agent team), 2026-11-22; owner rulings of 2026-11-22 (extension points are a trait and consumer-given names; no options beyond those). Amends [ADR-CFG-0002](ADR-CFG-0002.md) Context and its environment-override decision, and the variant-set decision, the typed-fields decision and the inventory of [ADR-CFG-0001](ADR-CFG-0001.md), as stated in the amendment decision of this record

- [ADR-CFG-0001](ADR-CFG-0001.md), [ADR-CFG-0002](ADR-CFG-0002.md):
  amended by the amendment decision of this record
- [ADR-CFG-0005](ADR-CFG-0005.md): the standard stack built on this engine
- [REQ-CFG-0005](../requirements/REQ-CFG-0005.md) through [REQ-CFG-0009](../requirements/REQ-CFG-0009.md)
