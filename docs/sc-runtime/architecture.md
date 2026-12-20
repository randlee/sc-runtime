# `sc-runtime` Architecture

**ID Range:** ADR-RT-0001 through ADR-RT-0008  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-30  
**Owner:** sc-runtime maintainers  

---

Crate-level architecture and ADRs for `sc-runtime`. Repo-level architecture is in
[`../architecture.md`](../architecture.md); this crate's requirements are in
[`requirements.md`](requirements.md); its boundary manifest is
`boundaries/sc-runtime/`. ADRs follow
the shared SC requirement and ADR templates. Every ADR here is Active
and binding; an ADR changes only through a later ADR that names it.

## Role

The single assembly point. It depends on the core transport/command crates;
ADR-RUN-0017 permits cron to depend temporarily only on the command port, and it is a dependency of the
daemon only. It
depends on `sc-transport` and `sc-command`, each with the `server` feature.
The edge `sc-runtime` → `sc-config` is absent
([ADR-RUN-0003](../architecture.md), [NFR-RT-0003](requirements.md)).
[NFR-RT-0003](requirements.md) owns this crate's allowed-dependency list:
`sc-transport`, `sc-command`, `sc-observability-types`, `axum`, `tokio`, `tokio-util`,
`futures-util`, `tower-http`, `utoipa-axum`, `utoipa`, `serde`, `rmcp`, `tracing`, and optional `tempfile` behind `test-util`.
Everything it receives from the project (config, stores, router, MCP service)
it passes through untouched. Observability is **not** initialised here; the
generated daemon constructs `sc-observability` and will inject a handle into
the builder and into `sc-cron` per
[observability-injection.md](observability-injection.md).

During the planned initial bridge, the injection boundary stores only an Arc
to `sc_command::observability::CanonicalLog` (ADR-RUN-0017). Direct registry
types supply canonical events; no full-logger edge is added.
`DaemonBuilder::logger` is available in every existing phase, preserves that
phase and replaces the previous handle. The handle lives through assembly and
serving; ownership of configuration, sinks, flushing and shutdown stays with
the application. Emission rejection never changes assembly or HTTP results.

## Public surface

| Item | Purpose |
|---|---|
| `Daemon::builder(&sc_transport::AppName, &DaemonConfig)` | start assembly |
| `DaemonBuilder::logger / shutdown_on / stores / routes / mcp / run / run_with_cleanup / run_with_cleanup_and_bound` | exactly eight methods; same-state logger and shutdown token, three project closures and three alternative Ready-state terminal runs; NFR-RT-0001, no new typestate or callback engine |
| `DaemonConfig` | `#[non_exhaustive]` settings the project loads; `transport` is flattened `sc_transport::TransportConfig` (`endpoint`, `instance_root`, `tcp_port`); `endpoint_flag` is `Option<String>` for `--endpoint` ([ADR-RT-0001](#adr-rt-0001-daemonbuilder-run-is-assembly-only-in-a-fixed-order), [REQ-RT-0001](requirements.md), [REQ-RT-0008](requirements.md)) |
| `RuntimeError` | error struct with private fields and accessors |
| `RuntimeErrorKind` | non-exhaustive enum naming the failing step returned by `RuntimeError::kind()` |
| `mcp_request_body(&axum::http::request::Parts)` | read-only original bounded HTTP JSON bytes for application-owned canonical validation, NFR-RT-0001 |
| `testing::DaemonFixture` | an isolated daemon per test; exposes a connected client, its endpoint string and its instance-root path |

Shape of use, from the design:

```rust
let app = sc_transport::AppName::new("my-app").expect("static name");
let result = sc_runtime::Daemon::builder(&app, &cfg.daemon)
    .stores(|| async { Stores::open(&cfg.stores).await })
    .routes(|stores| routes::router(stores))   // utoipa_axum::OpenApiRouter
    .mcp(|stores| mcp::service(stores))        // optional; an rmcp service
    .run()
    .await;
```

Names are illustrative until the contract sprint pins them; the shape is the
decision.

---

## ADR-RT-0003: The project's `Stores`, router and rmcp service pass through

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19, section "The crates" (`Stores` is a plain struct defined by the project); applies repo [ADR-RUN-0001](../architecture.md)  

### Context

A generated project has one or two stores, each a project-owned crate bound
to one sqlx driver (SQLite, Postgres). `sc-runtime` sits between the code
that opens those stores and the routes and MCP tools that use them. If it
constructed the stores itself it would need a sqlx dependency, knowledge of
each backend, and an opinion about how many stores a project has. The
repo-level decision is that the framework instantiates and the project wires,
with no wrapper around an axum, rmcp or sqlx type
([ADR-RUN-0001](../architecture.md)).

### Decision

`Stores` is a generic type parameter of the builder. Its value is produced by
the project's stores closure and handed only to the project's routes closure
and optional MCP closure. `sc-runtime` never reads a field of it, calls a
method on it, or requires a trait describing its contents. The
`utoipa_axum::OpenApiRouter` returned by the routes closure and the rmcp
Streamable HTTP service returned by the MCP closure are mounted as they are,
without being wrapped in an `sc-runtime` type. ("Mounted as they are" is superseded by
[ADR-RT-0007](staging/ADR-RT-0007/architecture.md) for the rmcp service and by
[ADR-RT-0008](staging/ADR-RT-0008/architecture.md) for the router.) `sc-runtime` adds no MCP
session store or other session state; running the rmcp service in stateless
mode is configured by the generated project's `mcp::service`
([REQ-RUN-0302](../requirements.md)). Opening pools and running
migrations happen inside the project's closure. API names are illustrative
until the contract sprint pins them.

Phase J amendment (token, allowed hosts and UI files): Phase-j (PRD-UI-01 to PRD-UI-05, [REQ-RT-0009](requirements.md) to
[REQ-RT-0013](requirements.md)) changes "mounted as given" in one respect: `.mcp(...)`
sets the rmcp service's cancellation token to a child of the daemon's drain token and,
when `DaemonConfig.allowed_hosts` is non-empty, turns off the service's own
allowed-hosts check so the router's check alone decides. Nothing else about
the service is touched and it is still not wrapped or re-exported.

Phase C MCP input clarification: The ordinary project-supplied StreamableHttpService enters through `.mcp(...)`.
Private middleware retains original JSON POST bytes in an HTTP extension under
the service's own max_request_body_bytes. The read-only `mcp_request_body` accessor
reads those bytes from ordinary request Parts, preserving headers and the absolute
deadline; GET/SSE are untouched. NFR-RT-0001 records this one minimal free function.
Runtime owns no protocol DTO, duplicate-key policy or cron dependency. The generated
cron tool reparses its sole canonical CronRequest from the original generic RPC
envelope before executing. Duplicate struct fields remain rejected by the DTO,
while arbitrary Value payloads and unrelated tools keep their own JSON semantics.
Normal serde_json is removed; test-only parsing is a dev dependency. No extra
public test middleware helper, RMCP wrapper or command registry is introduced.

### Rationale

If `sc-runtime` constructed the stores itself it would need a sqlx dependency,
knowledge of each backend, and an opinion about how many stores a project has.
Passing `Stores`, the router and the rmcp service through without wrapping keeps the
repo-level rule that the framework instantiates and the project wires, with no
wrapper around an axum, rmcp or sqlx type ([ADR-RUN-0001](../architecture.md)).

### Consequences

`sc-runtime` has no sqlx dependency, and a project with no database at all
can use it (for example with `Stores = ()`). Which route uses which store
stays entirely in project code. The crate cannot offer store-aware features
such as a database health check or a migration command; a project adds those
in its own router. The health route `sc-runtime` mounts therefore reports on
the process only.

### Alternatives Considered

- **A `Store` trait the framework calls** (for example `open`, `migrate`,
  `health`): rejected because it makes the framework define what a store is
  and forces every project store to fit it.
- **Built-in pool construction** from config inside `sc-runtime`: rejected
  because it requires a sqlx dependency and per-backend code in this crate,
  and sqlx requires one crate per database for checked queries.

### Implementation

Enforced by: the `forbidden_edges` entry `sc-runtime -> sqlx` in the
boundary manifest under `boundaries/sc-runtime/`, checked by
`sc-lint-boundary` through `just lint`; `cargo tree -p sc-runtime -e normal
--prefix none` printing no line beginning with `sqlx ` or `sqlx-`
([NFR-RT-0002](requirements.md)); the opaque-`Stores` tests required by
[REQ-RT-0003](requirements.md); `arch-qa` review that no public type wraps an
`axum`, `rmcp` or `sqlx` type.

### Related Documents

- [REQ-RT-0003](requirements.md)
- [REQ-RT-0004](requirements.md)
- [NFR-RT-0002](requirements.md)

---

