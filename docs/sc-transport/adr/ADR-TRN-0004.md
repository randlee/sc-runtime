# Architecture Decision: The `server` cargo feature gates axum and listener binding

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0004: The `server` cargo feature gates axum and listener binding

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

The crate `sc-transport` has two halves with different users. Listener
binding exists to feed `axum::serve` in a daemon, so it needs axum. Endpoint
resolution and the HTTP client are used by a CLI, and a CLI binary must link
none of axum, rmcp or sqlx: they would multiply its build time and binary
size.

### Decision

In `crates/sc-transport`, `bind(&Endpoint) -> Result<Listener, TransportError>`
and `Listener` are compiled only under `#[cfg(feature = "server")]`. In
`Cargo.toml` the feature `server` is not in `default`, and `axum` is
`optional = true`, enabled only by `server`. Endpoint resolution, the client
and `TransportError` are in the default build. Within this workspace only
the crate `sc-runtime` enables `sc-transport/server`; a generated `cli` crate
depends on `sc-transport` with default features. `Listener` is one type.
`local_endpoint` reports the bound address, including a TCP port assigned
for port `0`. The `axum::serve::Listener` associated stream and address are
opaque structs with private inners. They are `#[doc(hidden)]` and are not
facade items, because route code must not branch on the transport. Callers
use `Listener::local_endpoint` and `axum::serve`.

`crates/sc-transport/Cargo.toml` is a temporary single-crate workspace
(`[workspace] members = ["."]` plus `[workspace.package]`, with
`Cargo.lock` beside it) so this leaf can build and run
`sc-lint lint sc-boundary --root crates/sc-transport` before a-5 registers
the crate. a-5 deletes that `[workspace]` table, `[workspace.package]`, and
`Cargo.lock` when it adds the member. A package cannot belong to two
workspaces. Do not copy the leaf workspace into a generated consumer.

### Rationale

Both halves must agree on endpoints, so they belong in one crate. The
repository rule is that server-side code in the standalone crates sits
behind a `server` cargo feature that is off by default
([ADR-RUN-0003](../../architecture.md)).

### Consequences

A CLI that depends on `sc-transport` links tokio and reqwest but not axum.
CI must build and test the crate twice, with and without `server`, because
code behind a feature is otherwise not compiled. Cargo unifies features
across one build, so a workspace build that includes `sc-runtime` will
compile `sc-transport` with `server`, and a CLI built in that same build is
linked against the `server`-enabled crate. The property "a CLI links no
axum" is therefore defined for a CLI built as its own selection
(`cargo build -p cli`), and evidence must come from `cargo tree` on the CLI
or on this crate alone, not from a workspace build.

OPEN: Whether workspace-wide builds are exempt from the no-axum
property, or the crate must instead be split into a client crate and a
server crate, is not decided; the spike must measure it. The open point is
owned by [NFR-RUN-0001](../../requirements.md) and
[ADR-RUN-0003](../../architecture.md).

### Alternatives Considered

- Separate client and server crates (for example `sc-transport-client` and
  `sc-transport-server`). Not chosen because it doubles the crates to
  publish and version, and splits the shared endpoint resolver across crates
  or forces a third one. It is not equivalent to the feature: a crate split
  keeps axum out of a CLI even in a workspace-wide build, which the feature
  does not. It is reconsidered if the OPEN above is resolved against the
  feature.

### Implementation

Enforced by: `cargo tree -p sc-transport -e normal --prefix none`
printing no line beginning with `axum ` (the name followed by a space), and
the same command with `--features server` printing one; `just test` running
`cargo test -p sc-transport` and `cargo test -p sc-transport --features
server` ([REQ-RUN-0004](../../requirements.md)). The boundary manifest format
has no cargo-feature key, so `sc-lint-boundary` does not enforce this
decision; it enforces only the inter-crate edges of
[NFR-TRN-0003](../requirements/NFR-TRN-0003.md).

### Related Documents

Source: sc-runtime design, 2026-09-19; applies repo [ADR-RUN-0003](../../architecture.md)

- [NFR-TRN-0001](../requirements/NFR-TRN-0001.md)
- [REQ-TRN-0003](../requirements/REQ-TRN-0003.md)
