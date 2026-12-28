# sc-transport

Endpoint resolution and local HTTP between a daemon and its CLI, part of
[sc-runtime](https://github.com/randlee/sc-runtime). `sc-transport` resolves a
UDS or loopback-TCP `Endpoint` from an override, config, or the platform default,
computes a per-user instance root, and provides a `Client` that sends JSON `GET`
and `POST` requests over that endpoint. With the `server` feature, `bind`
returns a `Listener` that `axum::serve` accepts. Fallible functions return shared
`sc_error::Error` values; `TransportError::of(&error)` recovers the generated
plain-value variant, and causes are attached as the error's source.
The crate does not start daemons, retry for readiness, or decode
application envelopes.

## Example

Requires the `server` feature, plus `axum`, `serde` (with `derive`), and `tokio`
in your own dependencies.

```rust,no_run
use axum::{routing::get, Json, Router};
use sc_transport::{bind, Client};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Health {
    ok: bool,
}

#[tokio::main]
async fn main() -> Result<(), sc_error::Error> {
    // Bind an ephemeral loopback port and serve a router on it.
    let listener = bind(&"tcp:127.0.0.1:0".parse()?).await?;
    let endpoint = listener.local_endpoint()?;
    let app = Router::new().route("/health", get(|| async { Json(Health { ok: true }) }));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // Call it with the client.
    let client = Client::new(endpoint)?;
    let health: Health = client.get("/health").await?;
    assert!(health.ok);
    Ok(())
}
```

Without `server`, use `resolve_endpoint`, `resolve_endpoint_from_env`,
`instance_root`, `AppName`, and `TransportConfig` to pick the endpoint, then
`Client::new(endpoint)`. `Client::new` uses the default two-second connect and
request timeouts. Call `with_request_timeout` on the client to set a different
whole-request deadline while retaining the default connect policy.

## Feature flags

- `server`: enables `bind` and `Listener` (pulls in `axum`).
- `test-hooks`: exposes test-only timeout hooks on `Client`; not for production use.

Default features: none.

## MSRV

Rust 1.98.1.

## License

MIT
