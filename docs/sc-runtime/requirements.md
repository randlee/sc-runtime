# `sc-runtime` Requirements

**ID Range:** REQ-RT-0001 through REQ-RT-0014; NFR-RT-0001 through NFR-RT-0004  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-09-19  
**Owner:** sc-runtime maintainers  

---

Crate-level requirements for `sc-runtime`. Repo-level requirements are in
[`../requirements.md`](../requirements.md); this crate's architecture and ADRs
are in [`architecture.md`](architecture.md). Extracted from
[`../sc-runtime-design.md`](../sc-runtime-design.md). Entries follow the
shared SC requirement template: each item has the three sections
`Requirement Statement`, `Rationale` and `Success Criteria`, in that order.
Every id is binding and is never reused.

## Purpose

`sc-runtime` is the assembled daemon: a bootstrap that builds the parts and
hands them to the project. It is the single assembly point, reduced to
assembly only. It is a dependency of the daemon binary and of tests, never
of the CLI.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-RT-0001 through REQ-RT-0014 | Requirements | - |
| NFR-RT-0001 through NFR-RT-0004 | Non-functional requirements | - |

---

## REQ-RT-0001: `DaemonBuilder` and the fixed start-up order of `run()`

**Status:** Active  

### Requirement Statement

The crate `sc-runtime` (`crates/sc-runtime`) MUST expose a builder that
assembles and runs a daemon. The names below are pinned. The shape and the
order are binding. `run` exists only after `stores` and `routes` (consuming
typestate, [ADR-RT-0001](architecture.md)).

| Call | Argument | Required |
|---|---|---|
| `Daemon::builder(app, &daemon_config)` | `app`: `&sc_transport::AppName`; `daemon_config`: a `&DaemonConfig` the project has already loaded. This crate does not define `sc_runtime::AppName` | yes |
| `.stores(closure)` | an async closure taking no arguments that opens the project's stores and returns the project's own `Stores` value or an error | yes |
| `.routes(closure)` | a closure that receives the `Stores` value and returns a `utoipa_axum::OpenApiRouter` | yes |
| `.mcp(closure)` | a closure that receives the `Stores` value and returns an rmcp Streamable HTTP service | no |
| `.logger(handle)` | a `sc_command::observability::SharedCanonicalLog` (ADR-RUN-0017 initial bridge); optional in every builder state and replaces the fixed `sc-runtime` Noop | no |
| `.shutdown_on(token)` | a `tokio_util::sync::CancellationToken` that stops `run` when cancelled, in every builder state ([REQ-RT-0009](requirements.md)) | no |
| `.run().await` | none; returns `Result<(), RuntimeError>` | yes |
| `.run_with_cleanup(cleanup).await` | ready-state alternative terminal run with once-only asynchronous application cleanup | no |
| `.run_with_cleanup_and_bound(on_bound, cleanup).await` | Phase C ready-state alternative terminal run; reports the actual owned bound Endpoint, then preserves the same cleanup sequence | no |

Choose exactly one ready-state terminal run method. These alternatives add no
typestate, operation registry, library wrapper or new callback engine; all use
the same fixed startup/teardown runner. NFR-RT-0001 limits this exact surface.

The optional logger is a `SharedCanonicalLog` retained through `stores`,
`routes`, and `run` without adding a typestate. Repeated `.logger()` calls
replace and drop the prior handle; only explicit injection changes the fixed
`sc-runtime` identity. Library code never flushes or shuts down the logger.
Emission errors are best effort and cannot replace an HTTP or `RuntimeError`
result. `observability_contract` proves phase preservation, Arc ownership,
replacement, identity and unchanged failure behavior.

Intended use, in the `daemon/src/main.rs` of a generated project:

```rust
#[tokio::main]
async fn main() -> ExitCode {
    // config is loaded by the project with sc-config, before the builder
    let cfg: AppConfig = match sc_config::load("my-app") {
        Ok(cfg) => cfg,
        Err(e) => return report(e),
    };
    // observability is built and retained by the project, not by sc-runtime
    let observability = match daemon::observability::Observability::build(
        APP_NAME, log_root, &cfg.logging,
    ) {
        Ok(owner) => owner,
        Err(e) => return report_observability(e),
    };
    let logger = observability.logger();

    let app = match sc_transport::AppName::new("my-app") {
        Ok(app) => app,
        Err(e) => return report(e),
    };
    let result = sc_runtime::Daemon::builder(&app, &cfg.daemon)
        .logger(logger.clone())
        .stores(|| async { Stores::open(&cfg.stores).await })   // project-defined struct
        .routes(|stores| routes::router(stores))                // utoipa_axum::OpenApiRouter
        .mcp(|stores| mcp::service(stores))                     // optional; an rmcp service
        .run()
        .await;
    drop(logger);
    let shutdown = observability.shutdown();
    // project helper preserves a run error when shutdown also fails
    exit_code(prefer_run_error(result, shutdown))
}
```

`DaemonConfig` is a public struct of `sc-runtime`. It MUST implement
`serde::Deserialize`. This follows from the usage above: the project loads it
as the `daemon` section of its own config (`cfg.daemon`) through `sc-config`,
which deserialises with serde.

`run()` MUST perform exactly these five steps, in this order:

1. Take the `DaemonConfig` passed to `builder`. `run()` MUST NOT read a config
   file or an environment variable to load configuration. Honouring the
   `SC_ENDPOINT` override through the `sc-transport` endpoint resolver is not
   loading configuration ([REQ-RT-0008](requirements.md)).
2. Resolve the instance root (the per-user directory for `app`, or the one
   supplied explicitly) and take an OS exclusive lock on
   `<instance-root>/daemon.lock`.
3. Call the stores closure exactly once and await its result.
4. Build one `axum::Router` by merging: the router from the routes closure,
   a route serving the OpenAPI document produced by that `OpenApiRouter`, a
   health route, and, only if `.mcp(...)` was called, the rmcp service at
   `/mcp`. The relative order in which the routes closure and the MCP closure
   are called is not binding.
5. Bind through `sc-transport` (built with its `server` feature) and serve
   the merged router until SIGINT or SIGTERM. For a UDS endpoint, `bind`
   acquires and retains the endpoint-scoped lock required by REQ-TRN-0004
   before it inspects or replaces the socket. v0.1 binds exactly one listener.
   `TransportConfig` is `#[non_exhaustive]` and has no `additional_endpoints`
   field. It is one `axum::Router`, served on that listener.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../sc-transport/requirements.md)). How `run()`
obtains the instance root and the bind endpoint is
[REQ-RT-0008](requirements.md).

Endpoint text is resolved before the lock so an invalid endpoint does not
open stores or take the lock. Signal streams are registered before bind.
`run()` MUST NOT call the stores closure before the lock is held.
`run()` MUST NOT bind a listener before steps 1 to 4 have succeeded.
If a step fails, `run()` MUST return an `Err(RuntimeError)` and MUST NOT
execute any later step.
The builder MUST NOT offer hooks, callbacks or configuration that insert work
between steps or reorder them (decided in this document and recorded in
[ADR-RT-0001](architecture.md); the design lists the five steps and says the
crate is a bootstrap, not a framework layer).
`.logger(...)` only replaces the event handle carried by the builder. It is
available on `NeedStores`, `NeedRoutes`, and `Ready`, adds no typestate, and
does not add or reorder a `run()` step. The required transition remains
`NeedStores` -> `NeedRoutes` -> `Ready`.

v0.1 binds exactly one listener. `sc-transport` can bind either a Unix domain
socket or a TCP address ([REQ-TRN-0003](../sc-transport/requirements.md)).
`DaemonConfig` does not request a second listener.

`Daemon::builder(&sc_transport::AppName, &DaemonConfig)` returns a builder on
which `run` is not implemented. `.stores` takes `FnOnce() -> Fut` where `Fut`
is a future of `Result<S, RuntimeError>` and `S: Clone + Send + Sync + 'static`.
`.routes` takes `FnOnce(S) -> utoipa_axum::router::OpenApiRouter` after the
project has applied Axum state, so the router parameter is `()`. `.mcp` is
available only on that ready state, returns the same builder, and takes
`FnOnce(S) -> rmcp::transport::streamable_http_server::StreamableHttpService<Svc, Mgr>`.
The service is mounted as given. `.run().await` returns `Result<(), RuntimeError>`
only after `stores` and `routes`. `NeedStores`, `NeedRoutes`, and `Ready` are
`#[doc(hidden)]` typestate markers. They are not facade items.

`DaemonConfig` is `#[non_exhaustive]`. Field `transport` is
`sc_transport::TransportConfig`, flattened by serde, and carries `endpoint`,
`instance_root`, and `tcp_port`. Field `endpoint_flag` is `Option<String>`,
the `--endpoint` text the project's `main` already parsed. `SC_ENDPOINT` is
not a field. Field `allowed_hosts` is `Vec<String>` ([REQ-RT-0011](requirements.md)) and field `ui_dir` is `Option<PathBuf>` ([REQ-RT-0013](requirements.md)); both default to empty. A project's CLI cannot name `DaemonConfig`, because the CLI does
not depend on `sc-runtime`. It uses `TransportConfig` from `sc-transport`
with default features. `DaemonConfig` embeds that type.

### Rationale

Before this crate, every project hand-assembled lock, stores, router and
listener, each slightly differently. One builder makes start-up identical in
every project. The order is the safety property: the lock comes before the
stores so a second daemon never opens the local database, and binding comes
last so no request is accepted before it can be served.

### Success Criteria

1. A test in `crates/sc-runtime` builds a daemon whose stores, routes and MCP
   closures each append their name to a shared list, runs it on a tempdir
   instance root, and asserts the list has exactly three entries, that the
   first is `stores`, that the other two are `routes` and `mcp` in either
   order, and that `<instance-root>/daemon.lock` existed and was locked when
   the stores closure ran.
2. A test holds the lock on the instance root, calls `run()`, and asserts it
   returns `Err`, and that the stores, routes and MCP closures were never
   called and no listener was bound.
3. A test whose stores closure returns an error asserts `run()` returns `Err`,
   and that the routes and MCP closures were never called and no listener was
   bound (connecting to the endpoint fails).
4. A test that makes the bind fail (the TCP port is already in use) asserts
   `run()` returns `Err` after the stores closure ran, and that no request was
   served.
5. On Unix, a first daemon uses instance root `R1` and UDS override `S`. A
   second daemon uses distinct root `R2` and the same override `S`; its
   startup fails safely, the first daemon remains reachable through `S`, and
   the failed startup and cleanup do not remove `S`.
6. Inspection of the public API of `crates/sc-runtime`: `DaemonBuilder` has no
   public method other than `logger`, `stores`, `routes`, `mcp`,
   `shutdown_on`, `run`, `run_with_cleanup` and `run_with_cleanup_and_bound`. The three terminal
   run alternatives are implemented only on Ready.
7. A test deserialises a `DaemonConfig` from a JSON document with
   `serde_json` (a dev-dependency) and passes it to `Daemon::builder`; it
   compiles, which shows `DaemonConfig: serde::Deserialize`.

---

## REQ-RT-0002: Hard singleton through an OS lock on `daemon.lock`

**Status:** Active  

### Requirement Statement

`sc-runtime` MUST enforce that at most one daemon runs per instance root.
`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../sc-transport/requirements.md)). Tests supply a
tempdir as the explicit path.

- The mechanism MUST be an OS exclusive file lock, taken with `std::fs::File::try_lock`, on the file `<instance-root>/daemon.lock`.
- The lock MUST be taken by `run()` before the stores closure is called and
  before any listener is bound.
- The lock MUST be held until the process exits or `run()` returns. The
  additive ready-state `run_with_cleanup` MUST retain it until the supplied
  asynchronous cleanup finishes, on success and on startup errors. Successful
  stores and the runtime logger also remain owned through that callback.
- The attempt to lock MUST NOT block waiting for the holder: it is a
  non-blocking try-lock (decided in this document; the design states the
  exclusive lock but not whether the attempt waits). If another process holds
  the lock, `run()` MUST return a `RuntimeError` whose `kind()` is
  `RuntimeErrorKind::LockHeld` ([REQ-RT-0007](requirements.md)).
- In that case the stores closure MUST NOT be called and a listener MUST NOT
  be bound.
- The crate MUST NOT use a PID file or probe a port to detect another daemon.

A failure to open or lock `daemon.lock` that is not lock contention (for
example permission denied, or the instance root is not a directory) MUST make
`run()` return an error whose `kind()` is `RuntimeErrorKind::InstanceFailed`
without calling the stores closure. That kind is not `LockHeld` ([REQ-RT-0007](requirements.md)).

`run()` creates the instance root when the path is absent. It rejects an
existing file as `InstanceFailed` and then calls `create_dir_all` before it
opens `daemon.lock`. Whether `sc_transport::instance_root` itself creates a
directory stays with [REQ-TRN-0002](../sc-transport/requirements.md). This
crate creates the directory it is about to lock.

### Rationale

The daemon is the only process allowed to open the local database; two
daemons on one SQLite file would mean two writers. An OS lock is released by
the kernel whenever the process ends, including a crash, so there is no
stale-PID file to clean up and no race between checking and claiming.

### Success Criteria

1. A test starts one daemon on a tempdir instance root, then calls `run()` for
   a second daemon on the same instance root, and asserts the second returns
   the `RuntimeErrorKind::LockHeld` kind without blocking (the call returns
   within the test timeout while the first daemon is still running).
2. The same test asserts the second daemon's stores closure was never called
   (a flag set by the closure stays unset) and the first daemon still answers
   a request.
3. A test stops the first daemon, then starts a new daemon on the same
   instance root, and asserts it starts successfully even though
   `daemon.lock` still exists on disk.
4. The crate source acquires the lock with `std::fs::File::try_lock` and
   contains no code that writes or reads a PID file.

---

## REQ-RT-0003: The project's `Stores` type is opaque to `sc-runtime`

**Status:** Active  

### Requirement Statement

`Stores` is a plain struct defined by the generated project (for example one
holding a SQLite store and a Postgres store). In `sc-runtime` it MUST be a
generic type parameter of the builder.

- `sc-runtime` MUST obtain the `Stores` value only from the project's stores
  closure.
- `sc-runtime` MUST pass that value to the project's routes closure and, if
  present, the project's MCP closure, and MUST NOT do anything else with it.
- `sc-runtime` MUST NOT read a field of, call a method on, or require a trait
  describing the contents of `Stores`.
- The only bounds on the `Stores` parameter MUST be those needed to move it
  into the closures and across the async runtime (for example `Send`,
  `'static`, `Clone`). The exact bounds are pinned with the closure
  signatures by the contract sprint.
- `sc-runtime` MUST NOT open a database pool or run a migration. Those happen
  inside the project's stores closure, in the project-owned store crates.

`sc-runtime` does not depend on `sqlx`. That rule and its two checks (the
`cargo tree` command and the boundary manifest entry) are stated once, in
[NFR-RT-0002](requirements.md).

### Rationale

Which route uses which store is a project decision. If the framework knew
what a store was, it would need sqlx, knowledge of each backend, and an
opinion about how many stores exist. Keeping `Stores` opaque keeps all of
that in project code, and lets a project with no database use the crate.

### Success Criteria

1. A test in `crates/sc-runtime` runs a daemon with `Stores = ()` and another
   with a test-local struct that implements no trait beyond the pinned bounds;
   both compile and serve a request.
2. A test asserts the value produced by the stores closure is the value the
   routes closure and the MCP closure receive (the closure returns a struct
   holding a unique token; both closures assert the token).
3. Inspection of `crates/sc-runtime/src`: no `where` clause or trait bound on
   the `Stores` parameter names a trait defined by `sc-runtime`, and no code
   accesses a field or method of a `Stores` value.

---

## REQ-RT-0004: Routes mounted on the daemon's single router

**Status:** Active  

### Requirement Statement

In step 4 of `run()` (after the lock is held and the stores closure has
returned, before anything is bound), `sc-runtime` MUST build one
`axum::Router` containing the following. It is one `axum::Router`, served
unchanged on every listener `run()` binds.

| Mounted item | Source | Condition |
|---|---|---|
| The project's REST routes | the `utoipa_axum::OpenApiRouter` returned by the routes closure | always |
| The OpenAPI document as JSON (`openapi.json`) | the `utoipa` OpenAPI document produced by the same `OpenApiRouter` (utoipa-axum's `split_for_parts`) | always |
| A health route | supplied by `sc-runtime` | always |
| Request metrics at `GET /metrics` | per-router request and server-error counters supplied by `sc-runtime` | always |
| The MCP endpoint at `/mcp` | the rmcp Streamable HTTP service (`StreamableHttpService`) returned by the MCP closure, mounted with `Router::nest_service("/mcp", service)` | only if `.mcp(...)` was called |

- The routes closure MUST return a `utoipa_axum::OpenApiRouter`; `sc-runtime`
  MUST NOT define its own router type.
- The OpenAPI document served MUST be the one generated from the project's
  route registrations; `sc-runtime` MUST NOT require the project to register
  the document route itself.
- `sc-runtime` MUST mount the project's router and the rmcp service as given,
  without wrapping them in its own types.
- `sc-runtime` MUST NOT add an MCP session store or any other session state
  of its own. Configuring the rmcp service in stateless mode is done by the
  generated project's `mcp::service`, and is required of the template by
  [REQ-RUN-0302](../requirements.md); `sc-runtime` mounts what it is given.
- If `.mcp(...)` was not called, `sc-runtime` MUST NOT mount anything at
  `/mcp`; with no project route or fallback there, axum answers HTTP 404.
- MCP MUST NOT get a listener, port or process of its own; it is reachable
  only as `/mcp` on the one router.

v0.1 binds one listener ([REQ-RT-0001](requirements.md)).

The OpenAPI document route is `GET /openapi.json`. The body is the JSON
document from `OpenApiRouter::split_for_parts`.

`GET /health` returns status 200. The body is the `sc_command` success
envelope produced by the server-feature Axum `IntoResponse` for
`sc_command::Envelope::success`. The data is `{ "status": "ok" }`. That
conversion is the `sc_command` item `crates/sc-runtime/src` uses.

The paths `GET /health`, `GET /openapi.json`, `GET /metrics`, and `/mcp`
when `.mcp(...)` was called are reserved. `run()` inspects the project's
`OpenApiRouter` after the routes closure returns and before it mounts the
reserved routes. Overlap returns an error whose `kind()` is
`RuntimeErrorKind::RouteConflict` with code
`RUNTIME.ROUTE_CONFLICT` and does not bind. Axum is not allowed to panic on
the later `route` or `nest_service`. The stores closure has already run
because lock-then-stores-then-routes is the binding start-up order; the
check happens before reserved-route mount side effects and before bind.

### Rationale

One route registration yields both the router and the OpenAPI document, so
the document cannot drift from the routes. MCP shares the binary and the
port, so a project deploys and secures one endpoint. This item owns what
`sc-runtime` mounts; the product-level rule that one listener serves routes,
OpenAPI, health and `/mcp` is [REQ-RUN-0205](../requirements.md). The shape
(utoipa-axum plus rmcp in stateless mode on one axum router) is the Active
decision [ADR-RUN-0202](../architecture.md). The two facts still to be
verified by the spike sprint (that the library versions coexist, and that one
struct can serve as both the rmcp tool input and the OpenAPI schema) are held
separately in the Proposed [ADR-RUN-0203](../architecture.md); if one fails,
versions change and this shape does not.

### Success Criteria

1. A `DaemonFixture` test registers one project route, fetches `GET /openapi.json`,
   parses the body as JSON, and asserts the `paths` object contains that
   route's path.
2. A `DaemonFixture` test sends `GET /health` and asserts status 200 and the
   `sc_command` success envelope whose data is `{ "status": "ok" }`.
3. A `DaemonFixture` test built with an MCP closure sends an MCP `initialize`
   request over HTTP to `/mcp` on the endpoint the fixture exposes
   ([REQ-RT-0006](requirements.md)) and asserts a successful MCP response.
4. A `DaemonFixture` test built without an MCP closure requests `/mcp` and
   asserts HTTP 404.
5. One test calls a project route and performs criteria 1, 2, and 3 against
   the single endpoint of one fixture, showing that all of them are served by
   one router on one listener.
6. Inspection of `crates/sc-runtime/src` finds no MCP session manager, session
   store or session identifier handling.

---

## REQ-RT-0005: Graceful shutdown on SIGINT and SIGTERM

**Status:** Active  

### Requirement Statement

While serving (step 5 of `run()`), `sc-runtime` MUST begin graceful shutdown
when the process receives SIGINT or SIGTERM. Phase C target amendment: on
Windows Ctrl-C and Ctrl-Break trigger the same sequence. Register and poll
both listeners before instance lock/store setup/bind, retaining observed state.

On shutdown `run()` MUST:

1. Stop accepting new connections.
2. Let requests already in flight run to completion and send their responses.
3. Stop serving on the listener while retaining its UDS endpoint ownership.
4. Before returning, if the endpoint is a Unix domain socket, remove the
   selected socket file while the listener still holds its endpoint lock,
   then release that endpoint lock (decided in this document and
   ADR-TRN-0006). Do not delete the endpoint-lock file.
5. When using `run_with_cleanup`, await application cleanup after listener
   disposal while retaining successful stores and the instance lock, including
   on startup errors. Drop any unused startup closure before this callback.
   Before returning, release the lock on `<instance-root>/daemon.lock`.
6. Return `Ok(())` (decided in this document, following from the
   `Result<(), RuntimeError>` return type in [REQ-RT-0007](requirements.md)).

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../sc-transport/requirements.md)).

Steps 1 to 5 happen in that order. Endpoint cleanup must precede release of
endpoint ownership; the instance-root lock is released afterwards.

`run()` MUST NOT delete `daemon.lock`; releasing the lock is sufficient.
`run_with_cleanup` preserves this sequence and all existing runtime errors;
its infallible callback does not replace a primary startup/serve error. `run()`
uses empty cleanup by default. Callers MUST await the run future to completion:
dropping it or panicking cannot perform asynchronous cleanup.

The same six-step sequence MUST run when shutdown is started by cancelling
the token passed to `DaemonBuilder::shutdown_on` ([REQ-RT-0009](requirements.md)),
which `testing::DaemonFixture` uses to stop its own daemon
([REQ-RT-0006](requirements.md)). There is no other trigger.

The request-handler timeout and shutdown drain timeout are each 30 seconds.
When the handler deadline wins, the middleware returns the existing 503
envelope with code `RUNTIME.REQUEST_TIMEOUT`. When shutdown's drain deadline
wins first, it returns the existing 503 envelope with code
`RUNTIME.DRAIN_TIMEOUT`. In both cases the handler future is dropped, the
shutdown sequence continues, and a signal-initiated `run()` still returns
`Ok(())` after listener/endpoint/instance-lock cleanup. These constants and
wire outcomes are existing runtime behavior; Phase B observability reports
them but does not change them.

**OPEN:** Windows console close and service stop remain outside this signal
contract. Ctrl-Break is selected for Phase C; implementation is planned.

### Rationale

Daemons are restarted by people, by service managers and by tests. A restart
must not drop a request that was already accepted, and must not leave a
socket file behind that the next start or a client would trip over.

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated
machine, never on a developer's host
([NFR-RUN-0010](../requirements.md)).

1. A `#[cfg(unix)]` test starts a daemon in a child process with a route that
   blocks on a signal the test controls, sends a request, sends SIGTERM to
   the child while the request is in flight, then releases the handler and
   asserts the client receives the complete successful response.
2. The same test asserts the child then exits, that a new connection attempt
   after the signal fails, and that the socket file no longer exists.
3. The same scenario with SIGINT passes the same assertions.
4. After the child exits, a new daemon on the same instance root starts
   successfully, proving the lock was released.
5. A test asserts `run()` returns `Ok(())` after a signal-initiated shutdown
   (the child's exit code is the success code).
6. Windows native isolated child tests send CTRL_C_EVENT and CTRL_BREAK_EVENT
   through real process-group console events, proving early registration,
   in-flight drain/cancel, cleanup, clean exit and restart. Keep existing
   private in-process fixture trigger private; do not signal the test host.
7. An in-process coordinated test uses a route that blocks on a signal the
   test controls and a virtual clock advanced past 30 seconds. It proves the
   handler gets the 503 `RUNTIME.REQUEST_TIMEOUT` envelope and no later
   terminal response is emitted for that request.
8. A separate coordinated shutdown test uses a route that blocks on a signal
   the test controls and a virtual clock advanced past the 30-second drain.
   It proves the handler gets the 503 `RUNTIME.DRAIN_TIMEOUT` envelope. A
   real-I/O test drives drain expiry by a test signal and proves endpoint
   and instance-lock cleanup complete and `run()` returns `Ok(())`.

---

## REQ-RT-0006: Test fixture `DaemonFixture` in the `testing` module

**Status:** Active  

### Requirement Statement

`sc-runtime` MUST expose `sc_runtime::testing::DaemonFixture` for use in the
tests of generated projects and of this workspace. The name is illustrative
until the contract sprint pins it.

- Starting a fixture MUST create a new temporary directory and use it as the
  daemon's instance root (the directory that holds `daemon.lock` and, on
  macOS and Linux, the socket file `daemon.sock`), supplied to the daemon as
  an explicit instance-root path.
- The fixture MUST start the daemon through the same `Daemon::builder()` path
  as production: real `daemon.lock`, the project's stores, routes and optional
  MCP closures, a real listener bound through `sc-transport`.
- The fixture MUST expose an `sc_transport::Client` already connected to that
  daemon's endpoint (decided in this document).
- The fixture MUST expose its resolved endpoint, including in the string form
  accepted by the `--endpoint` flag and the `SC_ENDPOINT` environment
  variable, so that a test can point a plain HTTP or MCP client at the
  daemon, and so that an isolated-machine test can point the CLI binary at it
  (decided in this document). The string is produced
  by the endpoint-to-string conversion that `sc-transport` provides
  ([REQ-TRN-0001](../sc-transport/requirements.md)); `sc-runtime` does not
  format it.
- The fixture MUST expose its instance-root path (decided in this document).
- The fixture MUST stop its daemon by cancelling the token it passed to
  `DaemonBuilder::shutdown_on` ([REQ-RT-0009](requirements.md)), which runs
  the same shutdown sequence a signal starts (stop accepting, drain in-flight
  requests, close the listener, remove the socket file, release the lock:
  [REQ-RT-0005](requirements.md)). The fixture MUST NOT send a process
  signal, because a signal would stop every fixture in the test binary
  (decided in this document).
- Dropping the fixture MUST stop the daemon. The operation a test uses to stop
  it (drop, or an explicit async `shutdown()` if the contract sprint adds one)
  MUST return only after the listener is closed and, for a Unix domain socket
  endpoint, the socket file is removed (decided in this document).
- On platforms whose default endpoint is a Unix domain socket (macOS and
  Linux), any number of fixtures MUST be able to run at the same time inside
  one test binary under the default parallel test runner, with no shared
  socket, port, lock file or database file. On Windows the caller supplies a
  distinct endpoint for each fixture. The fixture does not choose one.
- The fixture MUST NOT use a fixed path such as `/tmp/...` or a path under the
  user's home directory.

`testing::DaemonFixture` sits behind the non-default cargo feature `test-util`
([NFR-RT-0003](requirements.md)). The temporary directory is `tempfile`, an
optional dependency of that feature only.

`DaemonFixture::start_with(builder, cleanup)` accepts a ready
`DaemonBuilder` constructed through production `Daemon::builder`, including
its stores, routes, logger and optional MCP service. The fixture replaces
the builder's instance root with a fresh temporary directory. Accessors
are `client()`, `endpoint()`, `endpoint_str()`, `instance_root()`, and
`shutdown()`. `endpoint_str()` is `Endpoint`'s `Display` (`uds:<path>` or
`tcp:<socket-addr>`), which `sc-transport` owns
([REQ-TRN-0001](../sc-transport/requirements.md)). The fixture does not format
that string and does not invent an endpoint. On Windows the caller supplies
`endpoint_flag`, `transport.endpoint`, or `transport.tcp_port` before
`start_with`. The parallelism test runs two fixtures.

### Rationale

Every generated project tests its operations against a real daemon. Without
an isolated fixture those tests would share one socket and one database and
could not run in parallel, and could collide with a developer's real daemon;
the repo-level rule that every test uses its own tempdir instance root and
runs in parallel is [NFR-RUN-0005](../requirements.md). The template's worked
example (`widget.create` and `widget.get`) ships with a test built on this
fixture ([REQ-RUN-0302](../requirements.md)). That test drives an MCP client
as well as REST, which is why the fixture must hand out its endpoint and not
only a connected client. It does not run the CLI binary; host-run tests never
do ([REQ-RUN-0312](../requirements.md)).

### Success Criteria

A criterion below that spawns a client child process on a developer's host
spawns a test helper, never the generated CLI binary
([REQ-RUN-0312](../requirements.md)).

1. A test starts a fixture, calls a project route through the fixture's
   client, and asserts the expected response.
2. A test starts several fixtures concurrently in one test binary, each writes
   a distinct value through its own daemon and reads it back, and each asserts
   it sees only its own value.
3. A test asserts two live fixtures report different instance-root paths and
   different endpoints, and a search of `crates/sc-runtime/src` finds no
   literal `/tmp` or home path.
4. A test stops a fixture (by drop, or by the explicit shutdown if one
   exists) and asserts, immediately and without polling, that connecting to
   its former endpoint fails and, for a Unix domain socket endpoint, that the
   socket file no longer exists.
5. A test spawns a child process with `SC_ENDPOINT` set to the fixture's
   endpoint string; the child resolves its endpoint through the
   `sc-transport` resolver, requests a project route, and the test asserts
   the child received that fixture's response.
6. A test stops one of two live fixtures and asserts the other still answers
   a request, showing the stop trigger is per fixture and not a process
   signal.
7. `cargo test -p sc-runtime` passes under the default parallel runner, and
   passes when two such runs execute at the same time.

---

### Phase C fixture cleanup target amendment

The single `DaemonFixture::start_with(builder, cleanup)` accepts a ready
builder plus a once-only asynchronous application cleanup closure and runs
production `run_with_cleanup` through the same internal runner. A caller
without application cleanup passes an empty asynchronous closure. On normal stop and startup errors, preserve
primary runtime error, drop unused setup closures before cleanup, retain
successful stores/logger/instance lock until cleanup finishes, release endpoint
in existing order, and physically join the fixture thread on shutdown/drop.
Tests coordinate blocked cleanup, lock contention, startup failure, parallel
fixtures, endpoint closure and startup-timeout no-detachment. No new public
shutdown trigger or alternate lifecycle is introduced. Implementation is c-3.

The existing transport/runtime binds port zero once and reports the actual
bound endpoint while retaining its listener. Cleanup fixtures preserve that
continuous ownership and public endpoint accessor; reserve/drop/rebind is
forbidden, as are retry/sleep/timeout workarounds for the port race. Add
ready-state `run_with_cleanup_and_bound(on_bound,cleanup)` for production
real-signal child tests: one callback after successful bind reports the actual
Endpoint while the listener remains owned; no callback on pre-bind failure.
The recipient confirms health before signaling. Ordinary run/run_with_cleanup
delegate with a no-op callback; existing error/cleanup/ownership order remains.
This extends REQ-RT-0001's public ready-state surface without a transport API
change or exposing the private fixture shutdown trigger.

## REQ-RT-0007: `run()` returns the typed error `RuntimeError`

**Status:** Active  

### Requirement Statement

`run()` MUST return `Result<(), RuntimeError>`. `RuntimeError` is a public
non-generic struct with private fields in `sc-runtime`. Public signatures
contain no `Box<dyn Error>`. Its `kind()` returns the public non-exhaustive
`RuntimeErrorKind` enum. The kinds are pinned. The inventory (failure mode,
stable code, cause payload, recovery text) is in
[the crate architecture](architecture.md#runtime-error-inventory).

| `RuntimeErrorKind` | Returned when |
|---|---|
| `LockHeld` | another process holds the lock on `<instance-root>/daemon.lock` |
| `StoresFailed` | the project's stores closure returned this value |
| `InstanceFailed` | the instance root or `daemon.lock` could not be prepared, and the lock is not held |
| `EndpointFailed` | endpoint resolution failed |
| `BindFailed` | `sc-transport` could not bind the listener |
| `ServeFailed` | signal registration or serving failed, or the graceful-drain backstop expired |
| `RouteConflict` | the project's router already defines `GET /health`, `GET /openapi.json`, `GET /metrics`, or `/mcp` |
| `UiDirRelative` | `DaemonConfig.ui_dir` is a relative path ([REQ-RT-0013](requirements.md)) |

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../sc-transport/requirements.md)).

- Each error MUST retain the underlying error (its `cause()` text and
  `source()`) so the caller can print it.
- `RuntimeError` MUST implement `std::error::Error`, `Debug` and `Display`.
- A caller MUST be able to distinguish the kinds by matching `kind()`; in
  particular "daemon already running" (`LockHeld`) MUST be distinguishable
  from "cannot bind" (`BindFailed`).
- `run()` MUST NOT call `std::process::exit`; mapping the result to an exit
  code is done by the project's `main`. That `run()` does not panic is
  [NFR-RT-0004](requirements.md).
- Every failure of `run()` MUST be returned as an `Err(RuntimeError)`. A
  failure in resolving the instance root or in opening `daemon.lock` is
  `InstanceFailed`, not `LockHeld`. A failure to parse or resolve the endpoint
  is `EndpointFailed`, not `BindFailed`.
- `StoresFailed` is non-generic. Its `code` is `&'static str`. Its `message`,
  `remediation`, and optional `cause` are stored as `String`. The application
  maps its store error through `RuntimeError::stores_failed` inside the stores
  closure; accessors return `&str` or `Option<&str>` for the text. For stores
  failures, `sc-runtime` does not name the foreign error type or expose it
  through `source()` for a downcast. Its store-error representation does not use observability types;
  the direct `sc-observability-types` dependency is permitted for injected
  logging under REQ-RUN-0309. There is no `AppName` kind and no
  `APP.INVALID_NAME` row. `run` does not construct `sc_transport::AppName`
  and does not use `unreachable!`.

`transport()` exposes a retained structured transport failure when present.
I/O failures retain an internal `IoCause` wrapper; it is not a facade type
([NFR-RT-0001](requirements.md)). Callers read cause text through `cause()`
and the underlying error through `std::error::Error::source`.

### Rationale

The generated `main.rs` turns the result into an exit code and a message for
a person or an agent. "A daemon is already running" calls for a different
action from "the port is taken" or "the database would not open", so the
caller needs a kind to branch on and not a string to parse.

### Success Criteria

1. A test holds the lock, calls `run()`, and matches the result against the
   `RuntimeErrorKind::LockHeld` returned by `kind()`.
2. A test whose stores closure returns an error matches the result against
   `RuntimeErrorKind::StoresFailed` through `kind()` and reads `code()` as
   `&'static str`, `message()` and `remediation()` as `&str`, and `cause()`
   as `Option<&str>`. The test does not call `source()` and does not downcast.
3. A test that makes the bind fail (TCP port already in use) matches the
   result's `kind()` against `RuntimeErrorKind::BindFailed`.
4. A test covers `ServeFailed`, or, if no deterministic trigger exists, an
   inspection confirms the error from `axum::serve` is mapped to `ServeFailed`
   and to no other kind.
5. A test passes an explicit instance root that is a regular file, not a
   directory, calls `run()`, and asserts `InstanceFailed`, that the error is
   not `LockHeld`, and that the stores closure was never called.
6. A test supplies an endpoint override that cannot be parsed as an endpoint,
   calls `run()`, and asserts `EndpointFailed` and that no listener was
   bound.
7. A compile-time assertion in the tests checks
   `RuntimeError: std::error::Error + Send + Sync + 'static`.

---

## REQ-RT-0008: `run()` resolves instance root and endpoint via `sc-transport`

**Status:** Active  

### Requirement Statement

This item says where the daemon's lock directory and listening endpoint come
from. `sc-transport` (`crates/sc-transport`) exposes two public functions that
a daemon and a CLI both use: an instance-root function, which returns the
per-user directory for an application name or passes through an explicitly
supplied path ([REQ-TRN-0002](../sc-transport/requirements.md)), and an
endpoint resolver, which returns a Unix domain socket path or a TCP socket
address by taking the first of: the `--endpoint` flag value, the `SC_ENDPOINT`
environment variable, the configured endpoint, the platform default
([REQ-TRN-0001](../sc-transport/requirements.md)). Their sketch names are
`instance_root(app)` and `resolve_endpoint(...)`; the names are illustrative
until the contract sprint pins them.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path; its default location is
undecided ([REQ-TRN-0002](../sc-transport/requirements.md)).

- In the daemon, the component that calls both functions is `run()` of
  `sc-runtime`. The generated `daemon/src/main.rs` MUST NOT need to call
  either.
- `run()` MUST obtain the instance root only by calling the `sc-transport`
  instance-root function, passing the `app` name given to `Daemon::builder`
  and the explicit instance root if one was supplied.
- `run()` MUST obtain the bind endpoint only by calling the `sc-transport`
  endpoint resolver, passing the same instance root it locks.
- `sc-runtime` MUST NOT contain endpoint logic of its own: it MUST NOT compute
  a socket path, choose a default address or port, parse an endpoint string,
  or apply a precedence between sources.
- The `--endpoint` flag value, the configured endpoint and the explicit
  instance root MUST reach `run()` inside the `DaemonConfig` passed to
  `Daemon::builder`. The builder MUST NOT gain a method for them.
  `endpoint_flag` carries the flag. `transport` embeds `TransportConfig`,
  whose `endpoint` and `instance_root` carry the other two.
- `sc-runtime` MUST NOT parse the command line. The project's `main` parses
  `--endpoint` and places the value in `DaemonConfig` before calling
  `Daemon::builder` (decided in this document; it follows from the builder
  taking only `app` and `&DaemonConfig`).
- The daemon MUST honour `SC_ENDPOINT`, because a CLI started with the same
  variable resolves to that endpoint and the two would otherwise never meet.
  Honouring `SC_ENDPOINT` through the resolver is not "loading configuration"
  in the sense of [REQ-RT-0001](requirements.md) step 1 and
  [NFR-RT-0002](requirements.md).
- The endpoint and instance-root portion of configuration MUST be a
  `serde::Deserialize` type exported by `sc-transport` with default features.
  `DaemonConfig` embeds it, and a project's CLI, which cannot name
  `DaemonConfig` because it does not depend on `sc-runtime`, uses it
  directly. The field split is recorded in [REQ-RT-0001](requirements.md).
  The `TransportConfig` field list is the one [REQ-TRN-0001](../sc-transport/requirements.md)
  froze.

Consequence, not a separate obligation: with an explicit instance root `R`
and no endpoint override, on macOS and Linux the lock file is
`R/daemon.lock` and the socket is `R/daemon.sock`, because both come from the
one instance root.

This item is decided in this document. The design states only that the
daemon binds "through sc-transport" and that `sc-transport` owns endpoint
resolution (instance root, `--endpoint`, `SC_ENDPOINT`); it does not name the
caller or the carrier.

`DaemonConfig.transport` is `sc_transport::TransportConfig` (`endpoint`,
`instance_root`, `tcp_port`). `DaemonConfig.endpoint_flag` is `Option<String>`.
`run` calls `sc_transport::resolve_endpoint_from_env` and passes the flag.
That function reads `SC_ENDPOINT`. The name `SC_ENDPOINT` does not appear in
`sc-runtime`. In-process parallel tests do not set the process environment.
A child process may set `SC_ENDPOINT` when it exercises the resolver.

### Rationale

The lock lives in the instance root and, by default, so does the socket. If
`sc-runtime` computed either on its own, the lock directory and the socket
directory could diverge, and a daemon could listen where no CLI looks. One
resolver in one crate, called by both binaries with the same inputs, is what
makes the CLI find the daemon. The builder keeps a fixed assembly order, so the
endpoint inputs use a named carrier, and `DaemonConfig` is the only value the project
hands to `run()`. The decision that one resolver is shared by daemon and CLI
is [ADR-TRN-0002](../sc-transport/architecture.md); the template-side
counterpart, that the generated `cli` and `daemon` each accept a global
`--endpoint` and resolve only through `sc-transport`, is
[REQ-RUN-0310](../requirements.md).

### Success Criteria

Criteria that start a daemon in a child process run only on an isolated
machine, never on a developer's host
([NFR-RUN-0010](../requirements.md)).

1. A `#[cfg(unix)]` test starts a daemon with an explicit instance root `R`
   (a tempdir) and no endpoint override, and asserts that while it serves,
   `R/daemon.lock` exists and is locked and `R/daemon.sock` exists and
   accepts a connection.
2. A test starts a daemon whose `DaemonConfig` carries an explicit instance
   root that is a fresh tempdir and an endpoint override (a UDS path in a
   second tempdir on Unix; a free loopback TCP port otherwise). A client that calls the `sc-transport` resolver with the same
   inputs and connects to the result receives a response from that daemon,
   and on Unix no socket file exists at the default path
   `<instance-root>/daemon.sock`.
3. On Unix, two daemon startups use distinct fresh instance roots but the
   same UDS endpoint override. The second fails before replacing the endpoint;
   the first remains reachable, and cleanup from the failed startup cannot
   remove the first daemon's socket.
4. A test starts a daemon in a child process with an explicit instance root
   that is a fresh tempdir, with `SC_ENDPOINT` set, and with no flag value or
   configured endpoint; a client resolving with the same `SC_ENDPOINT` value
   reaches it, and `daemon.lock` exists inside that tempdir.
5. `grep -rn "daemon\.sock\|127\.0\.0\.1" crates/sc-runtime/src` prints no
   line outside `#[cfg(test)]` code. The same holds for `SC_ENDPOINT`, because
   `run` calls `resolve_endpoint_from_env` and does not read the variable.
6. Inspection of `crates/sc-runtime/src`: outside `#[cfg(test)]` code, the
   only source of an instance-root path is the `sc-transport` instance-root
   function, the only source of an endpoint value is the `sc-transport`
   resolver, and there is no use of `std::env::args` or `std::env::args_os`.

---

## REQ-RT-0009: `shutdown_on` stops `run()` from code

**Status:** Active  

### Requirement Statement

**MUST statements:**

- `DaemonBuilder::shutdown_on(token)`, which takes a `tokio_util::sync::CancellationToken`, MUST be callable in every builder state and MUST make `run` start the shutdown sequence of [REQ-RT-0005](requirements.md) when `token` is cancelled.
- When `token` was cancelled before the listener was bound, `run` MUST start the shutdown sequence of [REQ-RT-0005](requirements.md) right after the bind.
- `DaemonBuilder` MUST report the bound endpoint only through the `on_bound` callback of `run_with_cleanup_and_bound`.

### Rationale

A desktop shell hosts the daemon in its own process and must stop it when the window closes ([ANC-013](../plans/phase-j/anchors.md)). A signal cannot do that: it stops every daemon in the process. One standard token is both the stop input and the token the MCP service already takes ([REQ-RT-0010](requirements.md)). The bound endpoint already has one report, `on_bound`; a second would be a second source of truth.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test builds a daemon on a temporary root with `tcp:127.0.0.1:0`, calls `shutdown_on(token)` and `run_with_cleanup_and_bound`, waits for `on_bound` to send the endpoint on a oneshot channel, cancels `token`, and asserts `run` returns `Ok(())`.
- [ ] A test cancels `token` before `run` starts and asserts `run` returns `Ok(())`.
- [ ] A test holds the lock of a temporary root, runs a second builder on that root with `run_with_cleanup_and_bound`, and asserts the result is `RUNTIME.LOCK_HELD` and `on_bound` was not called.
- [ ] Inspection of the public API of `crates/sc-runtime` finds `shutdown_on` and no other new public method, type or function that reports the bound endpoint.

### Dependencies

**Related:**

- [REQ-RT-0001](requirements.md), [REQ-RT-0005](requirements.md), [REQ-RT-0006](requirements.md), [NFR-RT-0001](requirements.md)

---

## REQ-RT-0010: Open streams end when shutdown begins

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When shutdown begins, `run` MUST end every open `/mcp` response stream by cancelling the cancellation token of the rmcp service mounted with `.mcp(...)`.
- When shutdown begins, `run` MUST end every open response body of a project route whose `content-type` is `text/event-stream`.
- When shutdown begins, `run` MUST NOT end a response body whose `content-type` is not `text/event-stream` before the drain bound of [REQ-RT-0005](requirements.md).

### Rationale

An open `/mcp` stream or event-stream client holds the connection, so `run` waits the full 30-second drain and then returns `RUNTIME.SERVE_FAILED` instead of `Ok(())`. A UI in a browser or chat host opens such streams. The rmcp service already ends its own streams from its token; only project event streams need the mapping.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test mounts a project route returning an axum `Sse` that yields one event and then stays pending, reads the event from a client, cancels the shutdown token, and asserts `run` returns `Ok(())`.
- [ ] A test mounts an rmcp service with `.mcp(...)`, reads the first frame of a streaming `/mcp` response, cancels the shutdown token, and asserts `run` returns `Ok(())`.
- [ ] A core test passes a non-event-stream body through the stream-ending layer after the drain token is cancelled and asserts the body is unchanged.

### Dependencies

**Related:**

- [REQ-RT-0004](requirements.md), [REQ-RT-0005](requirements.md), [REQ-RT-0009](requirements.md), [ADR-RT-0003](architecture.md)

---

## REQ-RT-0011: `Host` allow-list on a TCP listener

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.allowed_hosts` is non-empty and the listener is TCP, the router MUST answer a request whose `Host` header matches no entry with status 400 and a failure envelope of kind `invalid_input` and code `RUNTIME.HOST_REJECTED`; an entry is `host`, which matches any port, or `host:port`, which matches that port only.
- When `DaemonConfig.allowed_hosts` is empty, the router MUST NOT check the `Host` header.
- When the listener is a Unix domain socket, the router MUST NOT check the `Host` header.

### Rationale

A browser reaching the daemon through a proxy sends the public name in `Host`; a DNS-rebinding page sends its own. The list is data in `DaemonConfig`, so each app names its hosts. Empty keeps the 0.6.0 behaviour. A socket file is not reachable by DNS rebinding ([ADR-TRN-0005](../sc-transport/architecture.md)). No new error kind exists in `sc-command` for a 403, so the rejection is `invalid_input`.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with `allowed_hosts = ["btit.example.com", "localhost:7600"]` asserts `evil.example` gets 400 and `RUNTIME.HOST_REJECTED`, `btit.example.com:1` is accepted, `localhost:7600` is accepted and `localhost:7601` is rejected.
- [ ] A core test with an empty list asserts a request with `Host: evil.example` reaches a project route.
- [ ] A core test with a Unix domain socket listener and a non-empty list asserts a request with `Host: evil.example` reaches a project route.
- [ ] An adapter test starts `DaemonFixture` on `tcp:127.0.0.1:0` with `allowed_hosts` set and asserts a reqwest request with an explicit `Host` header gets a project route's envelope.

### Dependencies

**Related:**

- [REQ-RT-0004](requirements.md), [REQ-RT-0012](requirements.md), [ADR-TRN-0005](../sc-transport/architecture.md)

---

## REQ-RT-0012: `/mcp` uses one `Host` check

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.allowed_hosts` is non-empty, `.mcp(...)` MUST turn off the rmcp service's own allowed-hosts check, so that the router check of [REQ-RT-0011](requirements.md) alone decides for `/mcp`.
- When `DaemonConfig.allowed_hosts` is empty, `.mcp(...)` MUST leave the rmcp service's allowed hosts as given, which keeps rmcp's loopback default.

### Rationale

rmcp checks `Host` on `/mcp` against loopback names by default, so a proxied public name gets 403 there even when the router accepts it. Two checks with two lists would disagree. An empty rmcp list means allow-all, so the empty case must not clear it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with an empty list sends `/mcp` a request with `Host: evil.example` and asserts rmcp's 403.
- [ ] A core test with a non-empty list containing a public name sends `/mcp` a request with that `Host` and asserts it reaches the rmcp handler.

### Dependencies

**Related:**

- [REQ-RT-0011](requirements.md), [ADR-RT-0003](architecture.md), [NFR-RT-0001](requirements.md)

---

## REQ-RT-0013: Built UI served below the routes with an SPA fallback

**Status:** Active  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.ui_dir` is an absolute directory, the router MUST serve the files below it on GET requests that no project route, `/mcp`, `/health`, `/metrics` or `/openapi.json` matches, and MUST answer a GET with no matching file with the directory's `index.html`.
- When `DaemonConfig.ui_dir` is set, the router MUST NOT answer a non-GET request that no route matches with `index.html`.
- When `DaemonConfig.ui_dir` is a relative path, `run` MUST return `RuntimeErrorKind::UiDirRelative` with code `RUNTIME.UI_DIR_RELATIVE` before binding.
- When `DaemonConfig.ui_dir` is unset, the router MUST route exactly as without this field.

### Rationale

The browser presentation needs the daemon to serve the UI from one origin ([ANC-013](../plans/phase-j/anchors.md)); the HTTP UI is optional per app ([ANC-022](../plans/phase-j/anchors.md)), so unset changes nothing. The file serving uses tower-http, not hand-written code. A relative path would depend on the working directory, so the composition root resolves it once.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with a temporary directory holding `index.html` and `assets/app.js` asserts `GET /assets/app.js` returns the file and `GET /widgets/42` returns `index.html`.
- [ ] The same test asserts `POST /ops/unknown` returns 405, and `/health`, `/openapi.json`, `/metrics` and a project `POST` route are not answered by the fallback.
- [ ] A core test asserts a relative `ui_dir` fails with `RUNTIME.UI_DIR_RELATIVE` and an unset `ui_dir` leaves routing unchanged.
- [ ] A test with a project router that has its own fallback and `ui_dir` set pins the observed axum 0.8 behaviour, and the sprint records it in this record.
- [ ] An adapter test starts `DaemonFixture` on `tcp:127.0.0.1:0` with `ui_dir` set and asserts a reqwest request gets `index.html`.

### Dependencies

**Related:**

- [REQ-RT-0004](requirements.md), [REQ-RT-0007](requirements.md), [REQ-RT-0011](requirements.md)

---

## REQ-RT-0014: The served OpenAPI document declares the runtime's envelopes

**Status:** Active  

### Requirement Statement

**MUST statements:**

- `GET /openapi.json` MUST declare `GET /health` with a response whose body schema is the `sc-command` `Envelope`.
- `GET /openapi.json` MUST declare on every operation the failure statuses 400 and 503 that the runtime itself returns, each with the `sc-command` `Envelope` as its body schema, unless the project declared that status for the operation.
- `GET /openapi.json` MUST contain the `sc-command` `Envelope` and `OpError` schemas in its components.

### Rationale

A client built from the document must expect the bytes the daemon sends ([ANC-003](../plans/phase-j/anchors.md)). The runtime itself sends envelopes the project cannot declare: the health route, the rejected `Host` (400), malformed input (400) and the request and drain timeouts (503). The project declares its own success and failure responses, so the runtime adds only the statuses a project left out.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test fetches `/openapi.json` from a router with one project route that declares no failure status, and asserts `/health` is declared, the route declares 400 and 503 with the `Envelope` schema, and components hold `Envelope` and `OpError`.
- [ ] The same test with a route that declares its own 400 asserts that declaration is unchanged and 503 is added.
- [ ] A core test validates the real `GET /health` response body against the declared schema.

### Dependencies

**Related:**

- [REQ-RT-0004](requirements.md), [REQ-RT-0005](requirements.md), [REQ-RT-0011](requirements.md), [REQ-RUN-0203](../requirements.md)

---

## NFR-RT-0001: `sc-runtime` is assembly only, no registry, macro or wrapper

**Status:** Active  

### Requirement Statement

`sc-runtime` is a bootstrap, not a framework layer.

- The crate MUST NOT contain a command or operation registry (any structure
  in which a project registers operations for the framework to dispatch).
- The crate MUST NOT define or export a procedural or declarative macro.
- The crate MUST NOT define a public type that wraps an `axum`, `rmcp` or
  `sqlx` type. The project passes in an ordinary `utoipa_axum::OpenApiRouter`
  and an ordinary rmcp service, and they are mounted as given, except that
  `.mcp(...)` sets the service's cancellation token ([REQ-RT-0010](requirements.md))
  and, when `DaemonConfig.allowed_hosts` is non-empty, turns off its allowed-hosts
  check ([REQ-RT-0012](requirements.md)).
- The public surface MUST be limited to the following kinds of item. The
  names are pinned. `Daemon::builder` takes `&sc_transport::AppName`. This
  crate does not define or re-export `sc_runtime::AppName`. The `testing`
  module and `DaemonFixture` sit behind the non-default
  `test-util` feature.
  `#[doc(hidden)]` typestate markers `NeedStores`, `NeedRoutes`, and `Ready`
  appear in the builder signature and are not facade items.

| Kind of public item | How many | Name |
|---|---|---|
| Entry type whose only public function is the constructor that returns the builder | one | `Daemon` (`Daemon::builder`) |
| Builder type with exactly eight public methods: three project closure setters, one optional all-phase logger setter, one all-phase shutdown-token setter, and three alternative ready-state terminal run methods | one | `DaemonBuilder` (`stores`, `routes`, `mcp`, `logger`, `shutdown_on`, `run`, `run_with_cleanup`, `run_with_cleanup_and_bound`) |
| Configuration struct implementing `serde::Deserialize` | one | `DaemonConfig` |
| Error struct with private fields | one | `RuntimeError` |
| Error-kind enum | one | `RuntimeErrorKind` |
| Public module for tests, containing the fixture, behind `test-util` | one | `testing` (`testing::DaemonFixture`) |
| Read-only original MCP request body accessor | one | `mcp_request_body(&axum::http::request::Parts) -> Option<&[u8]>` |

- The crate MUST NOT have any other public item: no public trait, no public
  free function beyond `mcp_request_body`, no public macro, and no `pub use` of an item
  from another crate.

The generated `daemon` and `service` crates take `sc-command` directly as
fixed by [REQ-RUN-0301](../requirements.md). `sc-runtime` does not re-export
it, so the closed public-surface table above remains complete.

### Rationale

The repo-level decision [ADR-RUN-0001](../architecture.md) is that the
framework instantiates parts and the project wires them: operations are
ordinary async service functions, and REST, MCP and CLI are produced by the
standard derives of axum, rmcp and clap. A registry, macro or wrapper type in
this crate would put the framework back between the project and those
libraries, and would be code every project has to learn.

### Success Criteria

1. `crates/sc-runtime/Cargo.toml` has no `proc-macro = true` and the crate
   source contains no `macro_rules!` exported with `#[macro_export]`.
2. The `[public] facade` list of `boundaries/sc-runtime/sc-runtime.toml` is
   `Daemon, DaemonBuilder, DaemonConfig, RuntimeError, RuntimeErrorKind, mcp_request_body, testing`. It does not
   list `AppName`. It contains exactly one entry type, one builder type, one
   configuration struct, one error struct, one error-kind enum, the one read-only
   raw-body accessor and one test module, and nothing else. `IoCause` remains
   internal to the private error module and is not a facade item.
   `just lint` (which runs `sc-lint lint sc-boundary`) is clean. A default
   build does not expose `testing`. With `test-util`, the module exposes
   only `DaemonFixture`.
3. Inspection of the crate's rustdoc index (`cargo doc -p sc-runtime
   --no-deps`, and again with `--features test-util`): the builder type has
   exactly eight public methods (`stores`, `routes`, `mcp`, `logger`,
   `shutdown_on`, `run`, `run_with_cleanup`, `run_with_cleanup_and_bound`), the entry
   type has exactly one public function (`builder`), and the index does not
   list `sc_runtime::AppName`. `testing` appears only when `test-util` is on
   and exposes only `DaemonFixture`.
   The terminal run methods exist only in Ready; logger remains same-phase.
   Cleanup and bound receipt reuse the fixed runner; no additional public
   setter, registry, macro, wrapper, typestate or callback mechanism is allowed.
4. The `arch-qa` architecture review confirms no public type has a field or
   newtype payload of an `axum`, `rmcp` or `sqlx` type, and no registry
   structure exists.

---

## NFR-RT-0002: No sqlx, no `sc-observability`, no config loading

**Status:** Active  

### Requirement Statement

- `sc-runtime` MUST NOT depend on `sqlx` or any `sqlx-*` crate, directly or
  transitively.
- `sc-runtime` MUST NOT depend on the crate `sc-observability` or on its OTel
  export crate `sc-observability-otlp`, directly or transitively. It MUST NOT
  initialise logging, and MUST NOT re-export either crate.
- `sc-runtime` MUST NOT load configuration: it MUST NOT read a config file or
  call `sc_config::load`. It receives a `&DaemonConfig` that the project has
  already loaded.
- Honouring the `SC_ENDPOINT` endpoint override by way of the `sc-transport`
  endpoint resolver is not loading configuration and is required
  ([REQ-RT-0008](requirements.md)). No other environment variable may be
  read.

The only observability-related crate permitted in its dependency tree is
`sc-observability-types`. It is a direct dependency used only for the
injected canonical logger contract; the full runtime and OTel exporter remain
forbidden. The direct-depth cargo tree must contain the types crate and no
full-runtime line.

`sqlx`, `sc-observability`, and `sc-observability-otlp` are not workspace
members. sc-lint 0.8.0 rejects a forbidden edge whose target is absent, so
those names are not `forbidden_edges` entries. `cargo tree` enforces them.
The repo-level owner of the forbidden edges of all workspace library crates is
[REQ-RUN-0005](../requirements.md).

### Rationale

Stores are project-owned code, one crate per database backend, so sqlx
belongs there ([ADR-RUN-0301](../architecture.md)). Observability is
initialised directly by the project's `main.rs` with plain values, so that
neither this crate nor `sc-config` becomes unusable without it
([ADR-RUN-0004](../architecture.md)). Keeping config loading in `main.rs`
lets the project report a config error before anything else starts.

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
3. A search of `crates/sc-runtime/src` (excluding `#[cfg(test)]` code) finds
   no call to `sc_config::load`, no read of a config file, and no read of
   `SC_ENDPOINT`. `run` calls `sc_transport::resolve_endpoint_from_env`, which
   reads that variable.

---

## NFR-RT-0003: Allowed dependencies of the `sc-runtime` crate

**Status:** Active  

### Requirement Statement

The workspace library set includes `sc-config`, `sc-transport`, `sc-command`,
`sc-runtime`, `sc-runtime-db-sqlite`, and `sc-cron`. This item owns only the list of third-party
dependencies `sc-runtime` is allowed. The workspace-internal edges and the
forbidden edges of all workspace library crates are owned by
[REQ-RUN-0005](../requirements.md): `sc-runtime` is the assembly crate depending on the others
(cron temporarily depends only on command under ADR-RUN-0017), and `sc-config`, `sc-transport` and
`sc-command` MUST NOT depend on `sc-runtime` or on each other.

The normal (non-dev, non-optional) dependencies of `sc-runtime` MUST be exactly
the following.

| Dependency | Why it is needed |
|---|---|
| `sc-transport` with `features = ["server"]` | listener binding, the endpoint resolver and the instance-root function |
| `sc-command` with `features = ["server"]` | the axum response and rmcp tool-result conversions of the response envelope, including `GET /health`; temporary canonical port under ADR-RUN-0017 |
| `sc-observability-types` | canonical request lifecycle values; no sink construction or shutdown |
| `axum` | the merged `axum::Router` and serving |
| `http-body-util` | typed classification of MCP body length-limit errors |
| `tokio` | the async runtime and signal handling |
| `utoipa-axum` and `utoipa` | the routes closure returns `utoipa_axum::OpenApiRouter`, and the OpenAPI document is a `utoipa` type |
| `serde` | `DaemonConfig` MUST implement `Deserialize`, because the project loads it as `cfg.daemon` through `sc-config` |
| `rmcp` | `.mcp(...)` accepts the concrete `StreamableHttpService` and mounts it as given, except for its cancellation token and allowed hosts ([NFR-RT-0001](requirements.md)). This crate does not wrap that type and does not re-export it |
| `tokio-util` | `sync::CancellationToken` in `shutdown_on`, the drain token and rmcp's cancellation token |
| `futures-util` | `StreamExt::take_until` ends project event streams at shutdown ([REQ-RT-0010](requirements.md)) |
| `tower-http` with feature `fs` | `ServeDir` and `ServeFile` serve `ui_dir` ([REQ-RT-0013](requirements.md)) |

- The edge `sc-runtime -> sc-config` is absent. `sc-runtime` MUST NOT depend
  on `sc-config` and MUST NOT load configuration
  ([NFR-RT-0002](requirements.md)).
- `rmcp` is a direct dependency. `.mcp(...)` accepts the concrete rmcp
  service type and mounts it as given. `sc-runtime` does not wrap that type
  and does not re-export it ([ADR-RUN-0001](../architecture.md) point 4).
- `testing::DaemonFixture` sits behind the non-default cargo feature
  `test-util`. A production daemon build does not enable it and does not link
  the fixture. The temporary-directory crate is `tempfile`, an optional
  dependency of `test-util` only. It is not a normal dependency.
- `sc-runtime` MUST NOT depend on `sqlx`, `sc-observability` or
  `sc-observability-otlp` ([NFR-RT-0002](requirements.md)).
- `sc-runtime` is a dependency of a project's daemon binary and tests. That a
  project's CLI does not depend on it, and the `cargo tree -p cli` check for
  that, are owned by [NFR-RUN-0001](../requirements.md). Sprint a-6 runs that
  command.

### Rationale

The CLI must not link Axum, rmcp or sqlx, yet daemon and CLI both use
`sc-transport` and `sc-command`. The repo-level decision
[ADR-RUN-0003](../architecture.md) resolves this by putting server-side code
behind a `server` feature that is off by default; `sc-runtime` turns it on
for the daemon side. Whether a generated `daemon` crate also names
`sc-command` with `server` directly is open in
[REQ-RUN-0301](../requirements.md). A closed dependency list that matches
what the API actually names lets the boundary linter accept a conforming
crate. The exclusive lock uses `std::fs::File::try_lock` and adds no
third-party dependency.

### Success Criteria

1. `crates/sc-runtime/Cargo.toml` declares `sc-transport` with
   `features = ["server"]` and `sc-command` with `features = ["server"]`.
2. Every entry under `[dependencies]` in `crates/sc-runtime/Cargo.toml` is
   one of: `sc-transport`, `sc-command`, `sc-observability-types`, `axum`, `http-body-util`, `tokio`,
   `tokio-util`, `futures-util`, `tower-http`, `utoipa-axum`, `utoipa`, `serde`, `rmcp`, `tracing`, or optional `tempfile` enabled
   only by `test-util`. A search of `crates/sc-runtime/src` finds at least one
   `sc_command` use. The criterion fails when that use is absent.
   `cargo tree -p sc-runtime -e normal --prefix none` prints no `tempfile` or
   `tempdir` line. `cargo tree -p sc-runtime -e features --prefix none` shows
   `tempfile` only when `--features test-util` is set.
3. `sc-config` is not declared. A search of `crates/sc-runtime/src` finds no
   `sc_config` item.
4. The boundary manifest under `boundaries/sc-runtime/` records the same
   allowed dependencies under `[dependencies] allowed_dependencies`, and
   `just lint` (which runs `sc-lint-boundary`) is clean.

---

## NFR-RT-0004: No public function in `sc-runtime` panics

**Status:** Active  

### Requirement Statement

The repo-level rule is owned by [NFR-RUN-0009](../requirements.md): in each
of the four library crates, code reachable from a public function MUST NOT
use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`
or panicking `[]` indexing, and every fallible public operation returns
`Result<T, E>` with `E` the crate's own typed error enum. There is no
exception for a use that carries an explanatory comment. Test code is exempt.

Applied to `sc-runtime`:

- No public function or method of `sc-runtime` may panic on caller input or
  on the state of the environment (lock held, missing directory, port in use,
  stores failure, signal delivery).
- Every fallible public operation MUST return `Result<_, RuntimeError>`
  ([REQ-RT-0007](requirements.md)).
- Non-test code in `crates/sc-runtime/src` that is reachable from a public
  function MUST NOT use `unwrap`, `expect`, `panic!`, `unreachable!`,
  `todo!`, `unimplemented!` or panicking `[]` indexing.
- A panic raised inside a project closure is the project's; `sc-runtime` is
  not required to catch it.

`sc-runtime` adds no strictness beyond the repo-level rule.

### Rationale

These crates run inside long-lived daemons and under CLIs driven by agents; a
panic there is an outage or a failure no caller can parse. The repo-level
decision [ADR-RUN-0006](../architecture.md) is that every library API returns
`Result<T, E>` with one typed error enum per crate.

### Success Criteria

1. `grep -rn "unwrap()\|\.expect(\|panic!\|unreachable!\|todo!\|unimplemented!"
   crates/sc-runtime/src` prints no line outside `#[cfg(test)]` code, or each
   remaining match is shown by review to be unreachable from a public
   function. Review of the same code finds no `[]` indexing of a slice or map
   that can panic on a path reachable from a public function.
2. Four tests in `crates/sc-runtime`, each of which calls `run()` in a bad
   environment and asserts that the call returns an `Err(RuntimeError)` value
   and that the test thread did not panic: (a) the lock on the instance root
   is already held; (b) the stores closure returns an error; (c) the TCP port
   to bind is already in use; (d) the explicit instance root is a regular
   file, not a directory.
3. Inspection of the public API: every fallible public function or method of
   `sc-runtime`, including the constructor of `testing::DaemonFixture`,
   returns `Result<_, RuntimeError>`, and no public signature names
   `anyhow::Error` or `Box<dyn Error>`.


Phase C raw-input clarification: `mcp_request_body` only reads privately retained
original JSON POST bytes from ordinary RMCP HTTP Parts. The attachment retains
the service's configured byte cap, original headers, bytes and absolute deadline.
The application owns canonical DTO validation and arbitrary JSON payload semantics;
runtime adds no global duplicate-key rule or command registry. Requests outside
that path return None. This accessor is the sole free-function exception in
NFR-RT-0001. Normal serde_json is unnecessary and remains outside NFR-RT-0003's
exact dependency budget; JSON parsers used only in runtime tests are dev edges.
