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
A `shutdown_on(CancellationToken)` call in any builder state selects an additional
stop input; a second call replaces the token. A previously cancelled token starts
shutdown right after binding. Project event streams and rmcp streams end when
shutdown begins; other responses retain their drain budget.
Each request has a handler timeout. Applications with background work can use
`run_with_cleanup` to stop and join their tasks after the listener is disposed.

Built-in routes: `GET /health` is a liveness probe (it does not check stores),
`GET /openapi.json` serves the project document plus the health envelope schema
and default 400/503 envelope responses (project declarations are preserved), and an rmcp
service passed to `mcp` is mounted at `/mcp`.

## Example

```rust,no_run
use sc_runtime::{Daemon, DaemonConfig};
use sc_transport::AppName;
use utoipa_axum::router::OpenApiRouter;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), sc_error::Error> {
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
`codes`, and `mcp_request_body`. Fallible APIs return `sc_error::Error`;
use `RuntimeError::of(&error)` for the generated view and `std::error::Error::source`
for store, transport, and I/O causes. The stores closure returns its own shared
error, which becomes the source of `RUNTIME.STORES_FAILED`. See
[the error inventory](../../docs/sc-runtime/errors.md).

## Optional HTTP presentation

`DaemonConfig.allowed_hosts` accepts `host` (any port) and `host:port` (that
exact authority), with bracketed IPv6 literals. Names compare without ASCII
case. Invalid entries fail startup with `RUNTIME.HOST_ENTRY_INVALID`. On TCP,
a nonempty list rejects an unmatched or absent Host with a 400
`RUNTIME.HOST_REJECTED` envelope; UDS skips this check. With `/mcp` mounted, an
empty list keeps rmcp's default loopback Host policy. A configured list turns
off rmcp's duplicate check, so one router policy covers `/mcp` too.

Set `ui_dir` to an absolute built UI directory to enable tower-http static
serving and an `index.html` SPA fallback. Explicit project and runtime routes
win. With axum 0.8 this replaces the project's existing fallback. Unknown
non-GET requests return 405; HEAD behaves as GET without the body. Missing
files fall back to `index.html`; a missing directory/index returns 404. No
Cache-Control is added. A relative directory fails before lock/bind with
`RUNTIME.UI_DIR_RELATIVE`; there is no startup existence check.

Project-route 4xx responses with a media type other than `application/json`
become 400 `INPUT.INVALID` envelopes. An empty rejection body uses the
original status's canonical reason as the message. Project JSON 4xx and
`/mcp` responses are unchanged.

## Feature flags

- `test-util` (off by default): enables `sc_runtime::testing::DaemonFixture`,
  an in-process daemon for tests, and pulls in `tempfile` and
  `sc-transport/test-hooks`. Leave it off in production builds.

## MSRV

Rust 1.98.1.

## License

MIT
