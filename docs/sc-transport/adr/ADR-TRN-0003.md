# Architecture Decision: Response types and `OpError` mapping belong to the caller

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0003: Response types and `OpError` mapping belong to the caller

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

Two facts pull `sc-transport` toward knowing the types of the crate
`sc-command`. First, the CLI example in the sc-runtime design receives an
`Envelope<Widget>` from `client.post(...)`, and `Envelope<T>` is defined in
`sc-command`. Second, `DAEMON.NOT_RUNNING` is an error code in the sc-ai-cli
error convention, whose error type `OpError` is also defined in
`sc-command`. But the repository rule is that `sc-config`, `sc-transport`
and `sc-command` are standalone crates with no dependency edges among them,
so each can be published and used alone
([ADR-RUN-0003](../../architecture.md)).

### Decision

1. The `sc-transport` client methods `get` and `post` are generic over the
   response type `T: serde::de::DeserializeOwned`. The caller names the
   type, for example `Envelope<Widget>`. `sc-transport` never names
   `Envelope` or `OpError`.
2. `TransportError::DaemonNotRunning` is `sc-transport`'s own typed error
   variant. It carries `code: &'static str`, exactly `DAEMON.NOT_RUNNING`,
   the endpoint, and the cause. It carries no `suggested_action`, no
   `AppName`, no `sc_observability_types::ErrorCode`, and no `Remediation`.
   This crate does not name `daemon start`. The error-inventory table under
   ADR-TRN-0001 lists every variant.
3. Converting that code plus endpoint and cause into an `OpError` (including
   `ErrorCode` and `suggested_action`) is owned by `sc-command` as a published
   constructor that takes plain strings only, so `sc-command` still does not
   depend on `sc-transport`. The generated `cli` crate (a-6) calls that
   constructor and owns `suggested_action` for every `TransportError`. It
   does not embed a copy of the mapping in `main.rs`.
4. `crates/sc-transport/Cargo.toml` does not list `sc-command`,
   `sc-observability`, `sc-observability-types`, or `sc-observability-otlp`.

The method and type names above are the pinned public contract. This
decision was made in this document; the sc-runtime design does not state
where the mapping lives.

### Rationale

A dependency from `sc-transport` on `sc-command` would break the
standalone-crate rule of [ADR-RUN-0003](../../architecture.md).

### Consequences

There is no dependency edge among the standalone crates, and `sc-transport`
is usable by a daemon and CLI pair that does not use the sc-ai-cli envelope
at all. The cost is one published `sc-command` constructor per Phase A
decision, called from the generated CLI. The strings `DAEMON.NOT_RUNNING` and the
`OpError` field layout are defined in two crates that cannot check each
other at compile time.

### Alternatives Considered

- `sc-transport` depends on `sc-command` and returns `OpError` directly.
  Rejected because it adds an edge between two crates that must stay
  standalone, and forces every user of the transport to take the envelope.
- A shared types crate that both depend on. Rejected because it is a fifth
  crate to publish and version for the sake of two strings.

### Implementation

Enforced by: `cargo tree -p sc-transport -e normal --prefix none`, with
and without `--features server`, printing no line beginning with
`sc-config `, `sc-command `, `sc-runtime `, `sc-runtime-db-sqlite `,
`sc-cron `, `sc-observability `, `sc-observability-types `, or
`sc-observability-otlp `
([NFR-TRN-0003](../requirements/NFR-TRN-0003.md)). The `dependencies` integration test runs
that check. The boundary manifest's `forbidden_edges` records the
workspace-member edges [REQ-RUN-0005](../../requirements.md) requires, including
`sc-transport -> sc-runtime-db-sqlite`. sc-lint 0.8.0 exits 3 when a forbidden
target is absent from the workspace, so crates.io names and `sc-cron` (until
it is a member) stay off that list. The cargo-tree test is the gate for those
names. `axum` is allowed only with the
`server` feature. The manifest omits it because sc-lint 0.8.0 has no
feature key. `sc-lint lint sc-boundary --root crates/sc-transport` exits 0.
That the source never names `Envelope` or `OpError` is checked by the
inspection criterion of [REQ-TRN-0005](../requirements/REQ-TRN-0005.md).

### Related Documents

Source: decided in this document; applies repo [ADR-RUN-0003](../../architecture.md)

Amended: 2026-10-23 by sprint a-3. `DaemonNotRunning` carries `code`,
the endpoint, and the cause. Sprint a-1 (2026-10-24,
[ADR-RUN-0004](../../architecture.md)) kept the code a `&'static str`.

- [REQ-TRN-0005](../requirements/REQ-TRN-0005.md)
- [REQ-TRN-0006](../requirements/REQ-TRN-0006.md)
- [NFR-TRN-0003](../requirements/NFR-TRN-0003.md)
