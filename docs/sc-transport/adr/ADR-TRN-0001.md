# Architecture Decision: Client uses reqwest `unix_socket`, no custom connector

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0001: Client uses reqwest `unix_socket`, no custom connector

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

The client half of the crate `sc-transport` (`crates/sc-transport`) sends
HTTP requests from a CLI to a local daemon. On macOS and Linux the default
transport is a Unix domain socket (UDS); on Windows and for cross-host use
it is TCP. Most Rust HTTP clients historically spoke only TCP, so an early
draft of this project assumed HTTP over a Unix socket needed the
`hyperlocal` crate or a hand-written hyper connector. That is no longer
true: reqwest 0.13 provides `ClientBuilder::unix_socket(path)`.

### Decision

The client in `sc-transport` is a plain `reqwest::Client` from reqwest 0.13.
For a UDS endpoint it is built with
`reqwest::ClientBuilder::unix_socket(path)`. For a TCP endpoint it is built
normally and requests go to the base URL `http://<ip>:<port>`.
`crates/sc-transport/Cargo.toml` does not depend on `hyperlocal`. The crate
contains no type that implements a hyper or tower connector trait and no
code that writes or parses HTTP on a raw stream.

The client speaks plaintext `http://` only. `reqwest` is built without a TLS
feature, so `rustls` is not in the graph. Adding TLS later is a new feature,
not a default cost.

`Client::new(Endpoint)` stays the handoff constructor. v0.1 connect and
request timeouts are each two seconds, and the client has no header map.
That limit is not the permanent contract. The extension point is a future
`#[non_exhaustive] ClientOptions` and `Client::with_options(endpoint, options)`.
`Client::new` remains and uses the default options. Timeouts and default
headers are added on `ClientOptions`. v0.1 does not define that type.
A caller with a longer operation waits for that type; it does not fork the
client to set a timeout.

Error inventory:

Every `TransportError` variant is a `Result` value. `code()` returns the
stable code and is the source of truth; the `code` field is informational
and `code()` does not read it. Each struct variant is `#[non_exhaustive]`.
Variants that carry `cause` return that `TransportCause` from `Error::source`.
`TransportCause` is not a second `Result` error. a-6 maps the code to
`ErrorCode` and owns `suggested_action`. This crate carries neither.

| Variant | Failure | Stable code | Payload | Recovery |
|---|---|---|---|---|
| `InvalidName` | `AppName::new` rejected the string | `APP.INVALID_NAME` | `name`, `detail` | `detail` says empty, longer than 64 bytes, or which character was outside ASCII `A-Z`, `a-z`, `0-9`, `-`, `_` |
| `InvalidEndpoint` | Endpoint text did not parse | `TRANSPORT.INVALID_ENDPOINT` | `source`, `detail` | Use `uds:<path>` or `tcp:<socket-addr>`. An empty string is invalid |
| `MissingTcpPort` | Windows default has no `tcp_port` | `TRANSPORT.MISSING_TCP_PORT` | `code`, `detail` | `detail` says to set `TransportConfig.tcp_port` or pass a `tcp:` override. This crate has no default port |
| `InstanceRootUnavailable` | Per-user base directory is missing | `TRANSPORT.INSTANCE_ROOT_UNAVAILABLE` | `detail` | Set `XDG_RUNTIME_DIR` or `HOME` on Unix, or `LOCALAPPDATA` on Windows, or pass `TransportConfig.instance_root` |
| `DaemonNotRunning` | UDS path missing, or the connection was refused | `DAEMON.NOT_RUNNING` | `code`, `endpoint`, `cause` | Report the code, endpoint, and cause. `Error::source` is the cause. The variant has no `suggested_action`, no `AppName`, and no `ErrorCode`. This crate does not name `daemon start` |
| `ResponseDecode` | The body is not `T` | `TRANSPORT.RESPONSE_DECODE` | `status`, `cause`, `body_preview` | `body_preview` is a lossy UTF-8 prefix of at most 512 bytes. Read `status`, `cause`, and that preview. A body that is `T` is `Ok(T)` at every HTTP status |
| `TimedOut` | The 2s connect or request timeout elapsed | `TRANSPORT.TIMED_OUT` | `endpoint`, `cause` | v0.1 timeouts are fixed. The extension point is `ClientOptions` above. This is neither `DaemonNotRunning` nor `ResponseDecode` |
| `Request` | Other client failure, including a directory path and a UDS endpoint on non-Unix | `TRANSPORT.REQUEST` | `endpoint`, `cause` | Correct the endpoint. This is not a down-daemon signal |
| `Bind` | The listener could not bind | `TRANSPORT.BIND` | `endpoint`, `cause` | Free the address or create the parent directory. This crate does not create it |
| `UnsupportedEndpoint` | UDS was requested on non-Unix | `TRANSPORT.UNSUPPORTED_ENDPOINT` | `endpoint`, `cause` | Use a `tcp:` endpoint. Unix domain sockets are not available on this platform |
| `EndpointBusy` | Another listener holds the endpoint lock | `TRANSPORT.ENDPOINT_BUSY` | `endpoint`, `cause` | Leave the live socket in place |
| `NotASocket` | The UDS path exists and is not a socket | `TRANSPORT.NOT_A_SOCKET` | `endpoint`, `cause` | The path is left unchanged |

### Rationale

The project prefers standard crates used the documented way over code it
must own.

### Consequences

One well-known HTTP client serves both transports, and the UDS path adds no
code beyond one builder call. `unix_socket` exists only on Unix, so there is
no UDS client on Windows; that is why the Windows default endpoint is TCP on
`127.0.0.1`. The crate is tied to reqwest 0.13 or later.

### Alternatives Considered

- `hyperlocal`: a crate that adds a Unix-socket connector to hyper.
  Rejected because it is an extra dependency and a lower-level client API
  for something reqwest now does itself.
- A bespoke hyper connector: a type written in this crate that opens a
  `UnixStream` for hyper. Rejected because it is custom code to write, test
  and maintain where a standard tool already does the job.

### Implementation

Enforced by: inspection of `crates/sc-transport/Cargo.toml` (no
`hyperlocal`; `reqwest` at `0.13` with `json` and without `rustls`);
`cargo tree -p sc-transport -e normal --prefix none`, with and without
`--features server`, printing no line beginning with `hyperlocal ` or
`rustls ` (the name followed by a space). The same check is the
`dependencies` integration test. The `arch-qa` review agent checks the
source for a custom connector or hand-written HTTP.

### Related Documents

Source: sc-runtime design, 2026-09-19

- [REQ-TRN-0005](../requirements/REQ-TRN-0005.md)
- [NFR-TRN-0002](../requirements/NFR-TRN-0002.md)
