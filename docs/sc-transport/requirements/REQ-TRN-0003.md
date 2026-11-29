# Requirement: UDS and TCP listener binding behind the `server` feature

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0003: UDS and TCP listener binding behind the `server` feature

**Status:** Active  

### Requirement Statement

In the crate's public-surface sketch the public function and the bound
listener are `bind(&Endpoint) -> Result<Listener, TransportError>`
and `Listener`. `Listener` is one type for both transports. `local_endpoint`
returns the bound `Endpoint` (`TransportError::Bind` if the TCP address
cannot be read). A TCP port of `0` is reported as the port the operating
system assigned. `Listener` implements `axum::serve::Listener`.

v0.1 `TransportConfig` describes
exactly one endpoint. It has no `additional_endpoints` field. A later
dual-bind adds a field on that type. v0.1 does not ignore a reserved value.
Calling `bind` twice remains valid. Whether `sc_runtime::Daemon::builder()`
uses two listeners is owned by
[REQ-RT-0001](../../sc-runtime/requirements.md); a-5 copies the one-listener
decision into the root documents. This crate's dual-bind question is closed.

A bind failure is `TransportError::Bind` (`TRANSPORT.BIND`). The endpoint
lock already being held is `TransportError::EndpointBusy`
(`TRANSPORT.ENDPOINT_BUSY`). On a non-Unix target, `bind` of a UDS endpoint
returns `TransportError::UnsupportedEndpoint`
(`TRANSPORT.UNSUPPORTED_ENDPOINT`). Recovery tells the caller to use a
`tcp:` endpoint. The parent directory is not created.

**MUST statements:**

- When the cargo feature `server` of the crate `sc-transport` is enabled,
  the crate MUST expose a public function that takes a resolved endpoint (a
  UDS path or a TCP socket address) and returns a bound listener.
- The returned listener MUST be accepted by `axum::serve` (axum 0.8)
  together with an ordinary `axum::Router`.
- For a UDS endpoint the function MUST bind a Unix domain socket at the
  given path.
- For a TCP endpoint the function MUST bind the given socket address.
- When the TCP port is `0` the listener MUST let the caller read the actual
  bound address.
- One process MUST be able to hold a UDS listener and a TCP listener from
  this same time and serve the same router on both.
- A bind failure (for example the address is in use, or the directory does
  not exist) MUST be returned as an `Err` of the crate's error enum
  `TransportError`.

**MUST NOT statements:**

- The router and its handlers MUST NOT need any change that depends on
  whether the listener is UDS or TCP.
- The router and its handlers MUST NOT need any type parameter that depends
  on whether the listener is UDS or TCP.
- The router and its handlers MUST NOT need any wrapper that depends on
  whether the listener is UDS or TCP.
- The function MUST NOT panic.
- The function and the listener type MUST NOT exist in a build without the
  `server` feature.

### Rationale

`axum::serve` accepts a `tokio::net::TcpListener` or a
`tokio::net::UnixListener` with no change to routes, so the transport is a
configuration choice that route code never sees. Binding both at once serves
the case where a browser frontend needs TCP while the CLI stays on the
socket. The code is behind `server` because it needs axum, and a CLI that
uses this crate must not link axum.

### Success Criteria

1. A test compiled with `--features server` on Unix binds a UDS endpoint in
   a tempdir, serves a router with one `GET` route through `axum::serve`,
   requests that route over the socket, and asserts status 200 and the
   expected body.
2. A test compiled with `--features server` binds the TCP endpoint
   `127.0.0.1:0`, reads the bound address, serves the same router function,
   requests the route over TCP, and asserts status 200 and the expected
   body.
3. A test compiled with `--features server` on Unix binds one UDS and one
   TCP listener in the same process, serves the same router on both, and
   asserts the route answers on both.
4. The router-building function used by tests 1 to 3 is one function with no
   generic parameter or argument that names the transport.
5. A test binds a TCP address that is already bound and asserts the result
   is `Err` with a `TransportError`.
6. `cargo doc -p sc-transport` without the feature shows neither the bind
   function nor the listener type.
