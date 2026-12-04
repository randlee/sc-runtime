# sc-transport

`sc-transport` 0.1.0 is published on crates.io under the MIT license. The repository is <https://github.com/randlee/sc-runtime>.

`sc-transport` resolves local daemon endpoints, sends JSON `GET` and `POST`
requests with reqwest, and optionally binds UDS/TCP listeners when built with
the `server` feature. Failures are `TransportError` values; the crate does not
start daemons or decode application envelopes.

`TransportConfig.endpoint` remains available for one endpoint. Set
`TransportConfig.endpoints` for an ordered list; `resolve_endpoints` applies
the same flag, environment, config, and platform-default precedence as
`resolve_endpoint`. Repeat `--endpoint` to pass multiple values, or provide a
comma-separated `SC_ENDPOINT`. A UDS path cannot contain a comma. Endpoint
lists reject repeated values with `TRANSPORT.DUPLICATE_ENDPOINT`.

```toml
[daemon.transport]
endpoints = ["uds:/run/my-app/daemon.sock", "tcp:127.0.0.1:7400"]
```

```rust,no_run
use sc_transport::{resolve_endpoint, AppName, Endpoint, TransportConfig};

fn main() -> Result<(), sc_transport::TransportError> {
    let app = AppName::new("my-app")?;
    let mut config = TransportConfig::default();
    config.instance_root = Some(std::env::temp_dir());
    let endpoint = resolve_endpoint(
        &app,
        Some(std::ffi::OsStr::new("tcp:127.0.0.1:9")),
        None,
        &config,
    )?;
    let _endpoint: Endpoint = endpoint;
    Ok(())
}
```

Use [`Client`](src/client.rs) for async calls after you have an [`Endpoint`].
Enable `server` for [`bind`](src/server.rs) when wiring `axum::serve`.
