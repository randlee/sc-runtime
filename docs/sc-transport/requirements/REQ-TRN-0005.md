# Requirement: Typed HTTP client `Client` built on reqwest

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0005: Typed HTTP client `Client` built on reqwest

**Status:** Active  

### Requirement Statement

Definitions: The client methods are `get` and `post`.

In the design sketch the public HTTP client type is used as:

```rust
let client = sc_transport::Client::new(endpoint)?;
let widget: Envelope<Widget> =
    client.post("/ops/widget.create", &CreateWidget { name }).await?;
```

`Client::new(endpoint)` does not take an application name.
`DaemonNotRunning` carries no suggested action
([REQ-TRN-0006](REQ-TRN-0006.md)). The endpoint argument is the value
returned by the endpoint resolver of [REQ-TRN-0001](REQ-TRN-0001.md).

The UDS base URL is `http://localhost`.

Deserialisation runs for every HTTP status, including non-2xx. A body that
is `T` is `Ok(T)`. The caller chooses `T`.

No method may panic; every failure is a `TransportError` value.

The constructor signature is
`Client::new(endpoint: Endpoint) -> Result<Client, TransportError>`.
It stores the endpoint and builds the reqwest client. It does not contact
the daemon. An unreachable daemon is first reported by `get` or `post`.
Connect timeout and request timeout are each two seconds. The caller cannot
set them in v0.1. [ADR-TRN-0001](../adr/ADR-TRN-0001.md) reserves a future
`#[non_exhaustive] ClientOptions` and `Client::with_options` for timeouts
and default headers. v0.1 does not define that type. `Client::new` stays the
handoff constructor. On a non-Unix target, `Client::new` with a UDS endpoint
returns `TransportError::Request`. The resolver may still return that UDS
endpoint.

**MUST statements:**

- The crate `sc-transport` MUST expose, in its default build (no cargo
  features), a public HTTP client type.
- `Client::new(endpoint)` MUST take exactly one argument, an endpoint (a UDS path or a
  TCP address).
- `Client::new` MUST build a `reqwest::Client` (reqwest 0.13).
- For a UDS endpoint `Client::new` MUST configure the `reqwest::Client` with
  `reqwest::ClientBuilder::unix_socket(path)`.
- For a TCP endpoint `Client::new` MUST use the base URL
  `http://<ip>:<port>`.
- `get(path)` MUST send an HTTP `GET` to `path` on the endpoint given to
  `Client::new`.
- `post(path, &body)` MUST send an HTTP `POST` to `path` with `body`
  serialised as JSON, for any `B: serde::Serialize`.
- Each client method MUST be `async`.
- Each client method MUST deserialise the JSON response body into the
  caller-chosen type `T`, for any `T: serde::de::DeserializeOwned`.
- Each client method MUST return `Result<T, TransportError>`.

**MUST NOT statements:**

- `Client::new` MUST NOT perform any endpoint resolution of its own.
- `Client::new` MUST NOT read `SC_ENDPOINT`.
- `Client::new` MUST NOT read configuration.
- `Client::new` MUST NOT read the instance root
  ([REQ-TRN-0002](REQ-TRN-0002.md)).
- The crate MUST NOT name any concrete response type such as `Envelope<T>`.
- The crate MUST NOT depend on any concrete response type such as
  `Envelope<T>`.

### Rationale

This is the whole client a CLI needs: one constructor call and one call per
operation. Building on `reqwest` gives one well-known HTTP client for both
transports with no extra crate. Being generic over `T` keeps `sc-transport`
free of any dependency on `sc-command`, where the response envelope lives;
the two crates must stay independent so either can be used alone
([ADR-TRN-0003](../adr/ADR-TRN-0003.md)).

### Success Criteria

1. A test on Unix starts an HTTP server on a UDS path in a tempdir with a
   `POST` route that echoes a JSON struct, calls `Client::new` with that
   endpoint, calls `post` with a test struct
   `Req { name: String }`, and asserts the
   returned test struct `Resp` has the expected field values.
2. The same test over TCP on `127.0.0.1` with an ephemeral port.
3. A test calls `get` on a route that returns a fixed JSON document and
   asserts the deserialised value, over UDS and over TCP.
4. A test calls `get::<Resp>` on a route that returns the body `not json`
   and asserts an `Err` whose variant is not `DaemonNotRunning`.
5. Inspection of `crates/sc-transport/src` finds a call to
   `ClientBuilder::unix_socket` and no mention of `Envelope` or `OpError`.
6. The client compiles with default features: `cargo build -p sc-transport`
   (no `--features`) succeeds, and `cargo doc -p sc-transport` for that
   build lists the client type with its `new`, `get` and `post` methods.
