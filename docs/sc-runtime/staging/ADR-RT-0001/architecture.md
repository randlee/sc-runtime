## ADR-RT-0001: `DaemonBuilder` `run()` is assembly only, in a fixed order

**Status:** Active  
**Version:** 1.1.1
**Created:** 2026-09-19  
**Last Updated:** 2027-01-01
**Owner:** Rand Lee  
**Decision Date:** 2026-09-19  

Phase C narrow public-surface reconciliation: NFR-RT-0001's closed table and
rustdoc criterion include existing run_with_cleanup and the approved bound
receipt alternative run_with_cleanup_and_bound. These remain Ready-only
terminal alternatives through the same runner, with startup/teardown order
and ADR-RT-0005 ownership unchanged. The bound callback observes the owned
Endpoint after bind; it is not a registry, library wrapper, new typestate or
general callback mechanism. The router test utility is the only additional
free function authorized: it is gated by `test-util`, composes existing
middleware on an ordinary Axum router, and adds no builder method, callback,
lifecycle hook, or assembly behavior.

2026-10-31 amendment: ADR-RUN-0017 changes only canonical port ownership
to command for initial release; the existing command edge carries it. No
assembly phase, lifecycle or dependency budget is added. Upstream direct Arc
cleanup is future work.

2026-12-19 Phase J amendment: per PRD-UI-01 §7.1 and REQ-RT-0009, `shutdown_on`
joins the `DaemonBuilder` surface as an optional setter on all three states
that returns the same state, like `logger`; the builder's public methods
are those listed by NFR-RT-0001.

### Context

The crate `sc-runtime` (`crates/sc-runtime`) is the one place where a
generated project's daemon is put together: singleton lock, stores, router,
listener. An assembly point like this tends to grow into a framework layer
with lifecycle hooks, plugin points and a configurable start-up sequence.
Two repo-level decisions rule that out. The framework instantiates parts and
the project wires them in ordinary Rust, with no registry and no wrapper
types ([ADR-RUN-0001](../../../architecture.md)). The daemon is the only process
that opens the local database, guarded by an OS lock on
`<instance-root>/daemon.lock` ([ADR-RUN-0201](../../../architecture.md)), so
start-up order is a safety property and not a preference.
`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../../../sc-transport/requirements.md)).
The same crate owns the one endpoint resolver that the daemon and the CLI
share ([ADR-TRN-0002](../../../sc-transport/architecture.md)), so some component of
the daemon has to call it, and inputs can arrive only through the builder
methods listed by NFR-RT-0001.

### Decision

`DaemonBuilder` uses consuming typestate. The markers are `NeedStores`,
`NeedRoutes`, and `Ready`. `stores` consumes `NeedStores` and returns
`NeedRoutes`. `routes` consumes `NeedRoutes` and returns `Ready`. `run`
exists only on `Ready`. `mcp` is optional and is implemented only on
`Ready`. `logger` is optional on all three states and returns the same state;
it replaces the fixed `sc-runtime` Noop handle and creates no `NeedLogger`
state or run step. `shutdown_on` is optional on all three states and returns
the same state, like `logger`. The markers are `pub` so the builder can be named across crates.
They are `#[doc(hidden)]` and are not facade items.

`run()` on the builder returned by `Daemon::builder(&sc_transport::AppName, &daemon_config)`
does exactly five things, always in this order:

1. take the `DaemonConfig` the project already loaded;
2. resolve the instance root by calling the `sc-transport` instance-root
   function, then resolve the bind endpoint by calling the `sc-transport`
   endpoint resolver (endpoint resolution completes before the lock);
3. register SIGINT and SIGTERM streams, then take the exclusive lock on
   `<instance-root>/daemon.lock`;
4. call the project's stores closure, then merge the project's
   `utoipa_axum::OpenApiRouter`, the OpenAPI document route, a health route,
   and the rmcp service at `/mcp` if one was given;
5. bind through `sc-transport` last, and serve until SIGINT or SIGTERM. It is
   one `axum::Router`, served unchanged on every listener `run()` binds.
   ("Served unchanged" is superseded by [ADR-RT-0006](../ADR-RT-0006/architecture.md)
   and [ADR-RT-0008](../ADR-RT-0008/architecture.md).)

In the daemon, the component that calls the `sc-transport` instance-root
function and endpoint resolver is `run()`; the generated `main.rs` does not,
and `sc-runtime` has no endpoint logic of its own. The `--endpoint` flag
value (parsed by the project's `main`), the configured endpoint and an
explicit instance root reach `run()` inside `DaemonConfig`; the builder gains
no method for them. Honouring `SC_ENDPOINT` through the resolver is not
loading configuration. This paragraph is decided in this document
([REQ-RT-0008](../REQ-RT-0008/requirements.md)); the design says only that the daemon binds
"through sc-transport".

Endpoint resolution completes before the lock is taken, so an invalid
endpoint does not take the lock or open stores. Signal streams are registered
before bind. The lock is taken before the stores closure is called. Binding is
the last step. A failure in any step returns an `sc_error::Error` whose `RuntimeError::of`
value names the step, and no later
step runs.
The builder has no hook, callback, plugin registry or option that inserts
work between steps or changes their order (decided in this document; the
design lists the five steps and calls the crate a bootstrap, not a framework
layer). The caller-facing sequence is consuming typestate. `Daemon::builder` takes
`&sc_transport::AppName` and `&DaemonConfig` and returns a builder on which
`run` is not implemented. `stores` then `routes` consume the builder. `mcp`
and `run` exist only after `routes`. `mcp` is optional and returns the same
ready builder. `logger` is optional before or after either transition and
preserves `NeedStores` -> `NeedRoutes` -> `Ready`. This crate does not define
`sc_runtime::AppName`.

v0.1 binds exactly one listener. `TransportConfig` is `#[non_exhaustive]` and
has no `additional_endpoints` field. `sc-transport` can bind either kind of
listener ([REQ-TRN-0003](../../../sc-transport/requirements.md)). The resolver
returns one endpoint, and step 5 binds that endpoint.

`DaemonConfig.transport` is `sc_transport::TransportConfig`.
`DaemonConfig.endpoint_flag` is `Option<String>`. `run` calls
`sc_transport::resolve_endpoint_from_env`, which reads `SC_ENDPOINT`. The
name does not appear in this crate ([REQ-RT-0008](../REQ-RT-0008/requirements.md)).

### Rationale

Start-up order is a safety property and not a preference: the daemon is the
only process that opens the local database, guarded by the OS lock on
`<instance-root>/daemon.lock` ([ADR-RUN-0201](../../../architecture.md)), so
lock-before-stores and bind-last must not be configurable, because making them
configurable makes them breakable. The repo-level decision that the project
wires parts in ordinary Rust, with no registry and no wrapper types
([ADR-RUN-0001](../../../architecture.md)), rules out lifecycle hooks and plugin
points; the project's own closures already give it a place to run code at each
stage, and the design calls the crate a bootstrap, not a framework layer.

### Consequences

Start-up behaviour is identical in every project and can be read in one
function. A second daemon on the same instance root never opens the database,
and no request is accepted before the stores and routes exist. A project that
needs work between steps does it inside its own closure: for example, extra
start-up work goes in the stores closure, and extra routes or middleware go
in the routes closure. The crate cannot serve a project that needs a
different order; that project assembles its daemon by hand from `sc-transport`
and `sc-command`.

### Alternatives Considered

- **Lifecycle hooks** (`on_before_bind`, `on_after_stores` and similar):
  rejected because each hook is framework API a project must learn, and the
  project's own closures already give it a place to run code at each stage.
- **A plugin registry** in which components register themselves with the
  daemon: rejected because it puts a framework-owned abstraction between the
  project and axum and rmcp, which the repo-level decision forbids.
- **A configurable step order**: rejected because lock-before-stores and
  bind-last are safety properties; making them configurable makes them
  breakable.

### Implementation

Enforced by: the step-order and failure-stops-later-steps tests required
by [REQ-RT-0001](../REQ-RT-0001/requirements.md); the explicit-instance-root and
endpoint-override tests of [REQ-RT-0008](../REQ-RT-0008/requirements.md), and its check that
`grep -rn "daemon\.sock\|127\.0\.0\.1" crates/sc-runtime/src` prints no
line outside test code; `arch-qa` architecture review of the public surface
of `DaemonBuilder` (exactly the methods listed by NFR-RT-0001: `stores`, `routes`,
`mcp`, `logger`, `shutdown_on`, `doctors`, `mcp_sessions`, `run`, `run_with_cleanup`,
`run_with_cleanup_and_bound`; terminal runs are Ready-only).

### Related Documents

Amended by ADR-RT-0005 (`docs/sc-runtime/staging/ADR-RT-0005/architecture.md`) for the additive ready-state cleanup boundary. Source: sc-runtime design, 2026-09-19, section "The crates" (sc-runtime is a bootstrap, not a framework layer); applies repo ADR-RUN-0001 and ADR-RUN-0201 (`docs/architecture.md`). Also related: REQ-RT-0008 (`docs/sc-runtime/staging/REQ-RT-0008/requirements.md`) and ADR-TRN-0002 (`docs/sc-transport/architecture.md`).

**Requirements:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [NFR-RT-0001](../../requirements.md)

---
