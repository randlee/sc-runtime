# Architecture Decision: `sc-config` is synchronous; two dependencies plus two optional format crates

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-11-29  
**Owner:** sc-runtime maintainers  

---

## ADR-CFG-0003: `sc-config` is synchronous; two dependencies plus two optional format crates

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

`sc-config` (`crates/sc-config`) is linked into every daemon and every CLI
built on this repository, and is meant to be usable by any Rust program on its
own. It is the first call in `main`. The design lists the crate's dependencies as `serde`
and `serde_json`, states that `sc-observability` and its OTel export crate
(`sc-observability-otlp`) stay independent of `sc-config`, and records the
reload features as a note for later, possibly as a separate
`sc-config-tokio` crate. The owner decided on 2026-11-28 that YAML and TOML
go behind optional features on `sc-config` itself, chosen over a separate
crate.

The problem is that building automatic reloading, change notification and
async interop into `sc-config` now would bring an async runtime (`tokio`)
and a file watcher into every program that only reads its configuration
once at start-up, including small CLIs where compile time and binary size
matter.

### Decision

1. The `[dependencies]` table of `crates/sc-config/Cargo.toml` holds `serde`
   and `serde_json`, plus optional `serde-saphyr` (feature `yaml`) and
   `toml` (feature `toml`), as [NFR-CFG-0002](../requirements/NFR-CFG-0002.md) states. It
   holds no other dependency.
2. `sc-config` does not depend on `tokio`, on `sc-observability`, on
   `sc-observability-otlp`, or on any other crate of this workspace
   (`sc-transport`, `sc-command`, `sc-runtime`).
3. The public API is synchronous: no `async fn`, no returned `Future`, no
   spawned thread or task.
4. `sc-config` does not watch files, reload, or notify callers of changes.
5. If reload, change notification or async interop is built later, it goes
   into a separate crate, possibly named `sc-config-tokio`, that depends on
   `sc-config`. `sc-config` never depends on that crate, and these features
   are not added to `sc-config` behind a Cargo feature. The format features
   add parsing code only: no runtime, thread, task or I/O beyond the file
   read that already happens.
6. In `boundaries/sc-config/sc-config.toml`, `allowed_dependents` is
   `sc-config-py` only ([REQ-RUN-0005](../../requirements.md)), and
   `allowed_dependencies` is `serde`, `serde_json`,
   `serde-saphyr` and `toml`. Its
   `forbidden_edges` and the forbidden-name policy are owned by that manifest
   and [REQ-RUN-0005](../../requirements.md); `cargo tree -p sc-config -e normal --prefix none`
   fails the crates.io names in that policy. `[public] facade` lists every
   `lib.rs` export, checked by the test `facade_lists_every_export`
   (`crates/sc-config/tests/facade.rs`), because `sc-lint` does not compare
   the facade with the crate. The process-test helper
   `sc-config-load-helper` is autodiscovered from `src/bin/`, excluded from
   the published package, and is not a facade item.

### Rationale

Automatic reloading, change notification
and async interop are wanted eventually. Building them now would bring an
async runtime (`tokio`) and a file watcher into every program that only reads
its configuration once at start-up, including small CLIs where compile time
and binary size matter.

### Consequences

- A CLI built without the format features pays nothing for configuration
  beyond `serde` and `serde_json`, which it already links for its request
  and response types.
- Feature unification turns a parser on for every `sc-config` user in a
  build that enables it. This is accepted because a parser brings no runtime
  and no forbidden crate ([NFR-CFG-0002](../requirements/NFR-CFG-0002.md) criterion 3, run
  with `--all-features`).
- `load` can be called before an async runtime exists and from inside an
  async `main` alike. A load is a few small file reads, so blocking briefly at
  start-up is acceptable.
- Logging configuration can be read before logging is initialised, because
  this crate does not depend on `sc-observability`. The program passes the
  loaded values to `sc-observability` itself.
- Adding reload later is an additive new crate, not a breaking change to this
  one.
- A program that wants live reload in v0.1 must call `load` again itself.

### Alternatives Considered

- Async and reload support inside `sc-config` behind a Cargo feature.
  Rejected: cargo unifies the features of a crate across all packages built
  in one invocation, so under `cargo build --workspace` one crate enabling
  the feature would pull `tokio` into every other user of `sc-config` in that
  build, the CLI included; it also doubles the API surface to test. The same
  unification applies to the `server` feature of `sc-transport` and
  `sc-command`. Whether workspace-wide builds are exempt from the rule that a
  CLI links no server-side dependency, or those crates must be split into
  client and server crates instead, is recorded as **OPEN** in
  [NFR-RUN-0001](../../requirements.md) and
  [ADR-RUN-0003](../../architecture.md), to be measured by the spike. This ADR
  does not depend on the outcome: `sc-config` never puts reload,
  notification or async behind a feature. Its two format features, `yaml`
  and `toml`, add parsing code only.

### Implementation

Enforced by: `boundaries/sc-config/sc-config.toml`, checked by
`sc-lint lint sc-boundary`, whose `forbidden_edges` lists the workspace
crates `sc-config` must not depend on. [REQ-RUN-0005](../../requirements.md)
owns the full forbidden-name policy.
The `Cargo.toml` inspection in [NFR-CFG-0002](../requirements/NFR-CFG-0002.md) and
`cargo tree -p sc-config -e normal --prefix none`, run without and with
`--all-features`, fail a line beginning with a forbidden crate name followed
by a space, including `sc-observability-types`. The `async fn` and `.await`
grep in [NFR-CFG-0003](../requirements/NFR-CFG-0003.md) covers the synchronous rule.

### Related Documents

Source: sc-runtime design, 2026-09-19 (dependency list; reload, notification and async deferred)

- [NFR-CFG-0002](../requirements/NFR-CFG-0002.md): dependencies are `serde` and
  `serde_json`, plus two optional format crates
- [NFR-CFG-0003](../requirements/NFR-CFG-0003.md): synchronous API in v0.1; reload,
  notification and async out of scope
- [ADR-RUN-0007](../../architecture.md): the repository is async end to end on
  Tokio, and records `sc-config` as the synchronous exception
- [REQ-RUN-0005](../../requirements.md): owner of the workspace-internal edges
  and forbidden edges of all four crates
- [NFR-RUN-0001](../../requirements.md) and [ADR-RUN-0003](../../architecture.md):
  hold the OPEN on cargo feature unification under `cargo build --workspace`
