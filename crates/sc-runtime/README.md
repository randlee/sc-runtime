# sc-runtime

Daemon assembly for the sc-runtime workspace: one instance lock, the project's
stores, one router, and one listener, with graceful shutdown. The application
loads its configuration first and passes a `DaemonConfig` and an
`sc_transport::AppName` to `Daemon::builder`; this crate does not read a config
file. It builds on `sc-transport` (endpoint, listener) and `sc-command`
(request envelope).

`run` is available only after `stores` and `routes` are set; `mcp` is optional.
Inside `run` the order is signals, instance lock, stores, routes and optional
MCP, then bind. SIGINT, SIGTERM, and Windows Ctrl-C stop accepting
connections, drain in-flight requests up to a bound, and return `Ok(())`.
Each request has a handler timeout. Applications with background work can use
`run_with_cleanup` to stop and join their tasks after the listener is disposed.

Built-in routes: `GET /health` is a liveness probe (it does not check stores),
`GET /openapi.json` serves the project router's OpenAPI document, and an rmcp
service passed to `mcp` is mounted at `/mcp`.

## Example

```rust,no_run
use sc_runtime::{Daemon, DaemonConfig, RuntimeError};
use sc_transport::AppName;
use utoipa_axum::router::OpenApiRouter;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), RuntimeError> {
    let app = AppName::new("my-app").expect("valid app name");
    let config = DaemonConfig::default();
    Daemon::builder(&app, &config)
        .stores(|| async { Ok(()) })
        .routes(|()| OpenApiRouter::new())
        .run()
        .await
}
```

Crate-root exports: `Daemon`, `DaemonBuilder`, `DaemonConfig`, `RuntimeError`,
`RuntimeErrorKind`, and `mcp_request_body`.

## Feature flags

- `test-util` (off by default): enables `sc_runtime::testing::DaemonFixture`,
  an in-process daemon for tests, and pulls in `tempfile` and
  `sc-transport/test-hooks`. Leave it off in production builds.

## MSRV

Rust 1.98.1.

## License

MIT
