# Requirement: One layered engine over caller-supplied sources

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## REQ-CFG-0005: One layered engine over caller-supplied sources

**Status:** Active  

### Requirement Statement

Definitions: `Ok(None)` from a source's `load` means the source is absent and contributes nothing. `Layers` is the stack type of the layered engine, `Layer` is one layer, and `LayerSource` is the trait that a source implements. A source is a value added to a `Layers` stack with `Layers::push(source)`, and a source's `load` is the `load` method of `LayerSource`. An object-safe trait is a trait that can be used as a trait object. An unsealed trait is a trait that code outside the `sc-config` crate can implement, so `LayerSource` is unsealed when code outside the `sc-config` crate is able to implement `LayerSource`. Lowest first is push order, starting with the source that was pushed first. The value accumulated so far, also called the accumulated value, starts as `{}` and is the result of folding every layer below. The final value is the accumulated value after the highest layer is folded. `Resolved` is the type that `Layers::resolve()` returns, `resolve()` is short for `Layers::resolve()`, and `Resolved::deserialize::<T>()` is the method of `Resolved` that deserialises the final value into the caller's type `T`. `serde_json::from_value::<T>` is the `serde_json` function that deserialises a `serde_json::Value` into `T`. `ConfigError` is the crate's public error enum ([REQ-CFG-0004](REQ-CFG-0004.md)), and `Err` is the error result of a source's `load`.

This item covers the layered engine of `sc-config` (`crates/sc-config`):
`Layers`, the `LayerSource` trait and `Layer`. `Loader`
([REQ-CFG-0008](REQ-CFG-0008.md)) and `StandardLayers`
([REQ-CFG-0010](REQ-CFG-0010.md)) are stacks built on it; the crate has no
other load pipeline ([ADR-CFG-0004](../adr/ADR-CFG-0004.md)).

1. The `LayerSource` trait:

   ```rust
   pub trait LayerSource {
       fn load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>;
   }
   ```

   `base` is the value accumulated from the layers below, read-only.
2. `Layer::new(source: Source, value)` builds a layer; `source` is what
   provenance reports for all its leaves ([REQ-CFG-0007](REQ-CFG-0007.md)).
   `EnvSource` attributes each leaf to its own variable internally; the
   variables applied and the files read come from those sources.
   A key path is a list of string segments; criteria write it as
   `["a","b"]`.
3. `Layers::new()` creates an empty stack and `Layers::push(source)` adds a
   source as the new highest layer. Precedence is push order.
4. `Layers::resolve()` starts from `{}` and
   returns a `Resolved`. On a deserialise failure, `Deserialize.files` and
   `Deserialize.variables` list the files and variables that contributed
   (REQ-CFG-0004 criterion 7).
5. No layer is deserialised into `T` on its own
   (the deserialise-once decision of
   [ADR-CFG-0002](../adr/ADR-CFG-0002.md)).

**MUST statements:**

- `LayerSource` MUST be a public trait.
- The declaration of `LayerSource` MUST be `pub trait LayerSource { fn
  load(&self, base: &serde_json::Value) -> Result<Option<Layer>, ConfigError>;
  }`.
- `LayerSource` MUST be an object-safe trait.
- Code outside the `sc-config` crate MUST be able to implement `LayerSource`.
- `Layers::resolve()` MUST call each source's `load` once.
- `Layers::resolve()` MUST call the sources' `load` lowest first.
- `Layers::resolve()` MUST pass the value accumulated so far to each source's
  `load`.
- `Layers::resolve()` MUST skip a source whose `load` returns `Ok(None)`.
- `Layers::resolve()` MUST return the first `Err` from a source's `load`
  unchanged.
- `Layers::resolve()` MUST fold each layer onto the accumulated value with
  `merge` from [REQ-CFG-0001](REQ-CFG-0001.md).
- `Layers::load::<T>()` MUST equal `resolve()` followed by
  `Resolved::deserialize::<T>()`.
- `Resolved::deserialize::<T>()` MUST call `serde_json::from_value::<T>` once.
- `Resolved::deserialize::<T>()` MUST pass the final value to
  `serde_json::from_value::<T>`.

### Rationale

PR #153 added a second loader with its own file checks, environment order
and a fixed precedence. One engine over caller-supplied sources removes the
fork, and the public trait is the extension point: a consumer that needs a
keychain, a remote store or another file format writes a source.

### Success Criteria

Tests live in `crates/sc-config/tests` and use `ValueSource`
([REQ-CFG-0006](REQ-CFG-0006.md)) unless stated.

1. Stack `[{"a":1,"b":1}, {"a":2}]` resolves to `{"a":2,"b":1}`; pushed in
   reverse it resolves to `{"a":1,"b":1}`.
2. A source defined in the test file implements `LayerSource` and its value
   appears in the result.
3. A source returning `Ok(None)` leaves the result unchanged.
4. A source returning `Err` makes `load` return that error, and a source
   above it is never called (it holds a per-test `Arc<AtomicUsize>`).
5. An empty stack loads a `#[serde(default)]` struct as its default.
6. A `T` whose `Deserialize` increments a per-test `Arc<AtomicUsize>` is
   deserialised once for a three-layer stack.
7. A load over an existing `default.json` and an empty `local.json` that
   fails to deserialise lists both files in `Deserialize.files`.
