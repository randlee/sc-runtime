## REQ-RT-0001: `DaemonBuilder` call sequence and terminal run methods

**Status:** Active  
**Version:** 1.2.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

The crate `sc-runtime` (`crates/sc-runtime`) exposes this builder (consuming typestate, [ADR-RT-0001](../../architecture.md)). The public methods of `DaemonBuilder` are the eight listed by [NFR-RT-0001](../../requirements.md). The table below is a summary of [REQ-RT-0007](../REQ-RT-0007/requirements.md), [REQ-RT-0009](../REQ-RT-0009/requirements.md) and [REQ-RT-0021](../REQ-RT-0021/requirements.md).

| Call | Argument | Required |
|---|---|---|
| `Daemon::builder(app, &daemon_config)` | `app`: `&sc_transport::AppName`; `daemon_config`: a `&DaemonConfig` the project has already loaded. This crate does not define `sc_runtime::AppName` | yes |
| `.stores(closure)` | an async closure taking no arguments that opens the project's stores and returns the project's own `Stores` value or an error | yes |
| `.routes(closure)` | a closure that receives the `Stores` value and returns a `utoipa_axum::OpenApiRouter` | yes |
| `.mcp(closure)` | a closure that receives the `Stores` value and returns an rmcp Streamable HTTP service | no |
| `.logger(handle)` | a `sc_command::observability::SharedCanonicalLog` (ADR-RUN-0017 initial bridge); optional in every builder state and replaces the fixed `sc-runtime` Noop | no |
| `.shutdown_on(token)` | a `tokio_util::sync::CancellationToken` that stops `run` when cancelled, in every builder state ([REQ-RT-0009](../REQ-RT-0009/requirements.md)) | no |
| `.run().await` | none; returns `Result<(), sc_error::Error>` | yes |
| `.run_with_cleanup(cleanup).await` | ready-state alternative terminal run with once-only asynchronous application cleanup | no |
| `.run_with_cleanup_and_bound(on_bound, cleanup).await` | Phase C ready-state alternative terminal run; reports the actual owned bound Endpoint, then preserves the same cleanup sequence | no |

A project chooses exactly one ready-state terminal run method. These alternatives add no typestate, operation registry, library wrapper or new callback engine; all use the same fixed start-up and teardown runner ([REQ-RT-0016](../REQ-RT-0016/requirements.md)); what start-up step 4 assembles into the router is [REQ-RT-0020](../REQ-RT-0020/requirements.md). NFR-RT-0001 limits this exact surface.

`Daemon::builder(&sc_transport::AppName, &DaemonConfig)` returns a builder on
which `run` is not implemented. `.stores` takes `FnOnce() -> Fut` where `Fut`
is a future of `Result<S, sc_error::Error>` and `S: Clone + Send + Sync + 'static`.
`.routes` takes `FnOnce(S) -> utoipa_axum::router::OpenApiRouter` after the
project has applied Axum state, so the router parameter is `()`. `.mcp` is
available only on that ready state, returns the same builder, and takes
`FnOnce(S) -> rmcp::transport::streamable_http_server::StreamableHttpService<Svc, Mgr>`.
The service is mounted as given (superseded for the rmcp service settings by ADR-RT-0007 and for router rewriting by ADR-RT-0008). `.run().await` returns `Result<(), sc_error::Error>`
only after `stores` and `routes`. `NeedStores`, `NeedRoutes`, and `Ready` are
`#[doc(hidden)]` typestate markers. They are not facade items.

The optional logger is a `SharedCanonicalLog` retained through `stores`,
`routes`, and `run` without adding a typestate. Repeated `.logger()` calls
replace and drop the prior handle; only explicit injection changes the fixed
`sc-runtime` identity. Library code never flushes or shuts down the logger.
Emission errors are best effort and cannot replace an HTTP or run error
result. 
`.logger(...)` only replaces the event handle carried by the builder. It is
available on `NeedStores`, `NeedRoutes`, and `Ready`, adds no typestate, and
does not add or reorder a `run()` step. The required transition remains
`NeedStores` -> `NeedRoutes` -> `Ready`.

Intended use, in the `daemon/src/main.rs` of a generated project:

```rust
#[tokio::main]
async fn main() -> ExitCode {
    // config is loaded by the project with sc-config, before the builder
    let cfg: AppConfig = match sc_config::load(AppName::new("my-app")?) {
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

**MUST statements:**

- A terminal run method of `DaemonBuilder` MUST be callable only in the builder state reached after `stores` and then `routes`.

### Rationale

Amended 2026-12-27 (phase-m): the example loads configuration with `sc_config::load(AppName::new("my-app")?)` ([REQ-CFG-0025](../../../sc-config/requirements.md)); `RuntimeError` is no longer the run result type, so the logger sentence names a run error.

Before this crate, every project hand-assembled lock, stores, router and listener, each slightly differently. One builder with a fixed call sequence makes start-up identical in every project, and the typestate makes a daemon without stores and routes fail to compile.

Division note (2026-12-19): the other obligations formerly in this record moved to [REQ-RT-0015](../REQ-RT-0015/requirements.md) (`DaemonConfig` shape), [REQ-RT-0016](../REQ-RT-0016/requirements.md) (`run` start-up order), [REQ-RT-0017](../REQ-RT-0017/requirements.md) (`run` failure behaviour), [REQ-RT-0018](../REQ-RT-0018/requirements.md) (no configuration loading in `run`) and [REQ-RT-0019](../REQ-RT-0019/requirements.md) (no extension points in start-up).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of the public API of `crates/sc-runtime` finds the three terminal run methods implemented only on the Ready builder state, and the `DaemonBuilder` methods are those listed by [NFR-RT-0001](../../requirements.md).
- [ ] `observability_contract` proves logger phase preservation, Arc ownership, replacement, identity and unchanged failure behavior.

---
