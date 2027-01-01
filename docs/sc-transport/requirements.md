# `sc-transport` Requirements

**ID Range:** REQ-TRN-0001 through REQ-TRN-0020; NFR-TRN-0001 through NFR-TRN-0004, NFR-TRN-0007 through NFR-TRN-0008
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

---

Crate-level requirements for `sc-transport`. Repo-level requirements are in
[`../requirements.md`](../requirements.md); this crate's architecture and ADRs
are in [`architecture.md`](architecture.md). Extracted from
[`../sc-runtime-design.md`](../sc-runtime-design.md). Entries follow the
shared SC requirement template: each entry has the three sections
**Requirement Statement**, **Rationale** and **Success Criteria**, in that
order. Every id is binding and is never reused.

## Purpose

`sc-transport` is the connection between any local daemon and its CLI:
HTTP over a Unix domain socket or TCP. The daemon uses it to bind a listener
for `axum::serve`; the CLI uses it to find the daemon, connect, and get a clear
typed error when the daemon is not running. It is useful to any daemon and CLI
pair, not only sc-runtime ones.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-TRN-0001 through REQ-TRN-0020 | Requirements | - |
| NFR-TRN-0001 through NFR-TRN-0004, NFR-TRN-0007 through NFR-TRN-0008 | Non-functional requirements | - |

---

## REQ-TRN-0001: Endpoint resolution order in `sc-transport`

**Status:** Active  

### Requirement Statement

The crate `sc-transport` (`crates/sc-transport`) MUST expose one public
endpoint resolver that both a daemon binary and a CLI binary call to learn
where the daemon listens. The resolver's result MUST be one of exactly two
cases: a Unix domain socket (UDS) path, or a TCP socket address. In the
crate's public-surface sketch these are `Endpoint::Uds(PathBuf)` and
`Endpoint::Tcp(SocketAddr)`, produced by `resolve_endpoint(...)`.

The resolver MUST pick the first source below that supplies a value. This
precedence order is decided in this document; the sc-runtime design lists the
sources (`--endpoint`, `SC_ENDPOINT`, config, platform default) but not their
order.

| Order | Source | How the value reaches the resolver |
|---|---|---|
| 1 | the `--endpoint` command-line flag | The calling binary parses the flag (the crate MUST NOT depend on `clap` or parse `argv`) and passes the value, or "absent", as an argument. |
| 2 | the `SC_ENDPOINT` environment variable | The value of the process environment variable named exactly `SC_ENDPOINT`, passed to the resolver as an explicit argument (the value, or "absent"). |
| 3 | the endpoint from the caller's configuration | The caller passes it as an argument. The crate MUST NOT depend on `sc-config`. |
| 4 | the platform default | Computed by the crate, see below. |

The resolver MUST accept the `SC_ENDPOINT` value as an explicit input, so
that a caller or a test can supply it without changing the process
environment. The crate MAY also offer a convenience form of the resolver
that reads the variable itself. That form MUST read it with
`std::env::var_os("SC_ENDPOINT")`, MUST NOT use `std::env::var` or
`std::env::vars`, and MUST then call the explicit-input form. Both points
are decided in this document; the sc-runtime design names `SC_ENDPOINT` as a
source but does not say who reads it.

The platform default MUST be:

| Platform | Default endpoint |
|---|---|
| macOS and Linux | UDS at `<instance-root>/daemon.sock` |
| Windows | TCP on IP address `127.0.0.1`, with the port taken from the caller's configuration |

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path. On Unix the default base is
non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows it
is `LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](requirements.md)). `instance_root` does not create it.

The Windows address `127.0.0.1` is stated by the sc-runtime design. That the
Windows port comes from the caller's configuration is decided in this
document: the design states "port from config" for cross-host TCP and names
no port for the Windows default. The crate MUST NOT contain a literal TCP
port number that it uses as a default; TCP ports come only from an override
or from the caller's configuration ([ADR-TRN-0002](architecture.md)).

The endpoint and instance-root portion of a project's configuration MUST be
one public type exported by `sc-transport` with default features, and that
type MUST implement `serde::Deserialize`. This follows from two other binding
facts: the CLI and the daemon must give the resolver the same configuration
value, and a CLI MUST NOT depend on `sc-runtime`, so it cannot name
`sc_runtime::DaemonConfig`. `DaemonConfig` embeds this type
([REQ-RT-0001](../sc-runtime/requirements.md),
[REQ-RT-0008](../sc-runtime/requirements.md)); a CLI's configuration uses it
directly. The resolver takes source 3 and the explicit instance root from a
value of this type or from its fields.

A source value that cannot be parsed as an endpoint MUST produce an `Err` of
the crate's error enum `TransportError`. The resolver MUST NOT panic and MUST
NOT silently fall through to the next source in that case.

The crate MUST also provide, with default features, the reverse conversion:
from a resolved endpoint to the string form accepted by `--endpoint` and
`SC_ENDPOINT`. Parsing the rendered string MUST yield an endpoint equal to
the original. Any code that needs that string, including
`sc_runtime::testing::DaemonFixture`
([REQ-RT-0006](../sc-runtime/requirements.md)), obtains it from this
conversion and does not format it itself. This follows from REQ-RT-0006 and
[REQ-RT-0008](../sc-runtime/requirements.md), which bar `sc-runtime` from
holding endpoint logic. The conversion is `Display` and `FromStr` on
`Endpoint`: `uds:<path>` and `tcp:<socket-addr>`. `tcp:` takes a literal
`SocketAddr` and does not resolve DNS. An empty string is
`TransportError::InvalidEndpoint` and does not fall through.

Pinned by sprint a-3:

- The endpoint type is `Endpoint::{Uds(PathBuf), Tcp(SocketAddr)}`.
- The resolver is
  `resolve_endpoint(&AppName, flag: Option<&OsStr>, environment: Option<&OsStr>, &TransportConfig) -> Result<Endpoint, TransportError>`.
  `resolve_endpoint_from_env` is the convenience form and reads only
  `std::env::var_os("SC_ENDPOINT")`.
- An unparseable value is `TransportError::InvalidEndpoint`
  (`TRANSPORT.INVALID_ENDPOINT`).
- The configuration type is `TransportConfig`. It is `#[non_exhaustive]`
  and `serde::Deserialize`. Its fields are `endpoint: Option<String>`,
  `instance_root: Option<PathBuf>`, and `tcp_port: Option<u16>`. It has no
  `additional_endpoints` field. v0.1 binds exactly one listener per config.
  A later dual-bind adds a field on this type. v0.1 does not ignore a
  reserved value. `DaemonConfig` field names stay with
  [REQ-RT-0001](../sc-runtime/requirements.md); that type embeds
  `TransportConfig`.
- On Windows, a missing `tcp_port` with no override is
  `TransportError::MissingTcpPort` (`TRANSPORT.MISSING_TCP_PORT`). `detail`
  says to set `TransportConfig.tcp_port` or pass a `tcp:` override. This
  crate has no default TCP port.
- An override or `TransportConfig.endpoint` that names `uds:<path>` is a
  UDS endpoint on every platform, including Windows. The resolver returns
  it. `Client::new` and `bind` reject a UDS endpoint on non-Unix targets
  when they are used (`TransportError::Request` and
  `TransportError::UnsupportedEndpoint`).

Whether the project template writes a default TCP port into generated
configuration stays with [REQ-RUN-0301](../requirements.md). This crate does
not decide that.

### Rationale

A daemon and its CLI are separate binaries with no run-time coordination. If
they compute the endpoint differently they never meet, so one resolver used
by both makes disagreement impossible. UDS is the default on macOS and Linux
because access is controlled by file permissions and it needs no port and no
token, the same approach dockerd uses. Windows defaults to TCP because
reqwest's `ClientBuilder::unix_socket` exists only on Unix. Cross-host use
and browser frontends use TCP with a port from configuration; port ranges are
registered centrally in the synaptic-canvas repository. The override sources
exist so tests and multi-instance setups can point both binaries somewhere
else. `SC_ENDPOINT` is an explicit input because tests run in parallel in one
process, and a test that sets a process-wide environment variable breaks the
others. The configuration type lives here because this is the only crate
that both a CLI and a daemon depend on for endpoints. The callers are the
generated `cli` and `daemon`, which each accept `--endpoint`
([REQ-RUN-0310](../requirements.md)), and `sc-runtime`'s `run()`, which
resolves the daemon's bind endpoint only through this resolver
([REQ-RT-0008](../sc-runtime/requirements.md)).

### Success Criteria

1. A unit test in `crates/sc-transport` supplies all of sources 1, 2 and 3
   with three different valid endpoints and asserts the result equals the
   source 1 value.
2. A unit test supplies sources 2 and 3 only, both as explicit arguments,
   and asserts the result equals the supplied `SC_ENDPOINT` value.
3. A unit test supplies source 3 only and asserts the result equals the
   configuration value.
4. A unit test compiled only on Unix (`#[cfg(unix)]`) supplies no source,
   uses an explicit instance root `R` (a tempdir), and asserts the result is
   the UDS path `R/daemon.sock`.
5. A unit test compiled only on Windows (`#[cfg(windows)]`) supplies no
   override and a configuration port `P`, and asserts the result is the TCP
   address `127.0.0.1:P`.
6. A unit test supplies an unparseable source 1 value and asserts the result
   is `Err` with `TransportError::InvalidEndpoint`. The source 2 value is
   not returned.
7. Inspection of `crates/sc-transport` (source and tests) finds no call to
   `std::env::set_var` or `std::env::remove_var`; tests 1 to 6 pass
   `SC_ENDPOINT` as an argument and pass under the default parallel test
   runner.
8. `crates/sc-transport/Cargo.toml` lists neither `clap` nor `sc-config`.
9. Inspection of `crates/sc-transport/src` finds that the string
   `SC_ENDPOINT` is read, if at all, only through `std::env::var_os`, and
   finds no call to `std::env::var(` or `std::env::vars`.
10. `cargo doc -p sc-transport` with default features lists the public
    configuration type, and a test containing
    `fn assert_de<T: serde::de::DeserializeOwned>() {}` instantiated with
    that type compiles.
11. Inspection of non-test code in `crates/sc-transport/src` finds no
    literal TCP port number used as a default endpoint.
12. A unit test renders one UDS endpoint and one TCP endpoint to the string
    form, parses each string back as an explicit `--endpoint` value, and
    asserts the result equals the original endpoint, and asserts the literal
    strings `uds:<path>` and `tcp:<socket-addr>`.

---

## REQ-TRN-0002: Instance root directory resolution in `sc-transport`

**Status:** Active  

### Requirement Statement

The instance root is the one directory that holds a daemon's run-time files
for one application and one operating-system user: the UDS socket file
`daemon.sock` and the singleton lock file `daemon.lock`.

The crate `sc-transport` MUST expose a public function that takes an
application name (an [`AppName`](architecture.md), such as `"my-app"`) and
returns the default instance root path for that application and the current
user. The function is `instance_root(&AppName) -> Result<PathBuf, TransportError>`.
The crate-private function `instance_root_from_base(&AppName, Option<&Path>)`
is the path builder that receives the per-user base. It is not a facade item.

The default instance root MUST be a per-user location: two different
operating-system users MUST get different paths for the same application
name. Two different application names MUST give different paths for the same
user. The same application name and user MUST give the same path on every
call. The function MUST compute the path at run time from the operating
system or environment. The source MUST NOT contain a literal home-directory
or temp-directory path such as `/tmp` or `/Users/...`.

Every public function of the crate that uses an instance root (endpoint
resolution in particular) MUST also accept an explicitly supplied instance
root path, and MUST use that path unchanged in place of the default when it
is supplied.

Failure to determine the default location MUST be returned as an `Err` of
the crate's error enum `TransportError`. The function MUST NOT panic.

The default path MUST be built by one function inside the crate that
receives the per-user base location as an input (a path, or "absent"), so
that the per-user property and the failure case can be tested without
changing the process environment. The public function obtains the base
location from the operating system or environment and calls that function.
This structure is decided in this document.

The default base is decided by sprint a-3:

- Unix: non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`.
- Windows: non-empty `LOCALAPPDATA`.
- The instance root is `<base>/<app>`. `instance_root` does not create the
  directory. The caller creates it.
- An explicit `TransportConfig.instance_root` is used unchanged as the Unix
  default's directory (`<explicit>/daemon.sock`), not as `<explicit>/<app>`.
- Failure is `TransportError::InstanceRootUnavailable`
  (`TRANSPORT.INSTANCE_ROOT_UNAVAILABLE`).

`AppName::new` accepts ASCII `A-Z`, `a-z`, `0-9`, `-`, and `_`, length
1 through 64 bytes. Rejection is `TransportError::InvalidName`
(`APP.INVALID_NAME`). `detail` says whether the name was empty, longer than
64 bytes, or which character was outside that set. The type exposes `as_str`
and `AsRef<str>`. It does not implement `Deref`. Tests load
`tests/fixtures/app-name-vectors.json` and do not embed a second list.

### Rationale

The socket and the daemon lock live in the instance root, so the directory
is what identifies "this application's daemon for this user". Daemon and CLI
must derive it the same way or the CLI looks for the socket in the wrong
place. The explicit override exists for tests: every test that touches the
filesystem or starts a daemon must use its own tempdir as instance root so
that tests run in parallel and never touch a developer's real daemon
([NFR-RUN-0005](../requirements.md)).

### Success Criteria

1. A unit test calls the default resolution twice with the application name
   `"app-a"` and asserts both results are equal.
2. A unit test calls the default resolution with `"app-a"` and `"app-b"` and
   asserts the two paths differ.
3. A unit test supplies an explicit instance root `R` (a tempdir) and asserts
   that endpoint resolution with no other source returns `R/daemon.sock` on
   Unix, that is, `R` is used unchanged and the default is not consulted.
4. Inspection of `crates/sc-transport/src` finds no string literal that
   starts with `/tmp`, `/home`, `/Users` or `C:\`.
5. No test in `crates/sc-transport` creates a file under the default
   instance root; every test that writes files uses a tempdir.
6. A unit test calls the path-building function with the application name
   `"app-a"` and two different per-user base locations `B1` and `B2` (two
   tempdirs) and asserts the two results differ, the first starts with `B1`
   and the second starts with `B2`.
7. A unit test calls the path-building function with the base location
   absent and asserts the result is `Err` with a `TransportError`, with no
   panic.
8. Inspection of `instance_root` finds that the base location is
   `XDG_RUNTIME_DIR` or `HOME` on Unix and `LOCALAPPDATA` on Windows, read
   at run time with `std::env::var_os`.

---

## REQ-TRN-0003: UDS and TCP listener binding behind the `server` feature

**Status:** Active  

### Requirement Statement

When the cargo feature `server` of the crate `sc-transport` is enabled, the
crate MUST expose a public function that takes a resolved endpoint (a UDS
path or a TCP socket address) and returns a bound listener. In the crate's
public-surface sketch these are `bind(&Endpoint) -> Result<Listener, TransportError>`
and `Listener`. `Listener` is one type for both transports. `local_endpoint`
returns the bound `Endpoint` (`TransportError::Bind` if the TCP address
cannot be read). A TCP port of `0` is reported as the port the operating
system assigned. `Listener` implements `axum::serve::Listener`.

The returned listener MUST be accepted by `axum::serve` (axum 0.8) together
with an ordinary `axum::Router`. The router and its handlers MUST NOT need
any change, type parameter or wrapper that depends on whether the listener
is UDS or TCP.

For a UDS endpoint the function MUST bind a Unix domain socket at the given
path. For a TCP endpoint the function MUST bind the given socket address.
When the TCP port is `0` the listener MUST let the caller read the actual
bound address.

One process MUST be able to hold a UDS listener and a TCP listener from this
same time and serve the same router on both. v0.1 `TransportConfig` describes
exactly one endpoint. It has no `additional_endpoints` field. A later
dual-bind adds a field on that type. v0.1 does not ignore a reserved value.
Calling `bind` twice remains valid. Whether `sc_runtime::Daemon::builder()`
uses two listeners is owned by
[REQ-RT-0001](../sc-runtime/requirements.md); a-5 copies the one-listener
decision into the root documents. This crate's dual-bind question is closed.

A bind failure (for example the address is in use, or the directory does not
exist) MUST be returned as an `Err` of the crate's error enum
`TransportError`. The function MUST NOT panic.

The function and the listener type MUST NOT exist in a build without the
`server` feature.

A bind failure is `TransportError::Bind` (`TRANSPORT.BIND`). The endpoint
lock already being held is `TransportError::EndpointBusy`
(`TRANSPORT.ENDPOINT_BUSY`). On a non-Unix target, `bind` of a UDS endpoint
returns `TransportError::UnsupportedEndpoint`
(`TRANSPORT.UNSUPPORTED_ENDPOINT`). Recovery tells the caller to use a
`tcp:` endpoint. The parent directory is not created.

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

---

## REQ-TRN-0004: UDS socket file permissions and stale-file replacement

**Status:** Active  

### Requirement Statement

This requirement applies to the listener-binding function of the crate
`sc-transport` (sketched as `bind(&Endpoint)`, behind the `server` cargo
feature) when the endpoint is a UDS path.

1. After a successful bind the socket file MUST be accessible only to the
   operating-system user that owns the process: the file's permission bits
   for group and for others MUST all be zero (`mode & 0o077 == 0`). These
   permissions are the only access control on a UDS listener
   ([ADR-TRN-0005](architecture.md)).
2. Before inspecting or removing an existing UDS socket file, `bind` MUST
   acquire a nonblocking OS-exclusive endpoint lock at the sibling path
   `<socket-path>.lock`. The returned `Listener` MUST retain that lock for
   its lifetime. Failure to acquire it is a typed bind error and MUST NOT
   inspect, remove, or replace the socket file. The lock path is formed by
   appending the literal `.lock` to the full socket path, not by replacing
   its extension.
3. Once it holds the endpoint lock, `bind` MUST remove an existing stale
   socket file and bind the new socket at the same path. It MUST NOT fail
   with "address in use" merely because a socket file was left by a process
   that no longer holds the endpoint lock. It MUST NOT use a connect probe
   or process check to infer liveness.
4. Cleanup MUST remove the socket only while the same `Listener` still holds
   the endpoint lock. A failed competing bind or its cleanup MUST NOT remove
   another listener's socket. This endpoint lock is distinct from
   `<instance-root>/daemon.lock`: the runtime lock serializes one application
   instance before stores open, while the endpoint lock protects an arbitrary
   overridden UDS path shared by otherwise different instance roots. The
   endpoint-lock file is never deleted; releasing the OS lock is sufficient
   and avoids a remove/recreate inode race.

Points 2, 3 and 4 are decided in this document
([ADR-TRN-0006](architecture.md)); the sc-runtime design states only that
file permissions restrict access to the user.

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path. On Unix the default base is
non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows it
is `LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](requirements.md)). `instance_root` does not create it.

Removing the old file and setting the permissions happen once, at bind time.
They are outside the request path, so they do not conflict with the rule
that request handling never blocks ([NFR-RUN-0002](../requirements.md)).

The socket file mode is `0o600`. The mode is set on the socket file only.
The instance-root directory is left unchanged. When the existing path is not
a socket, `bind` returns `TransportError::NotASocket`
(`TRANSPORT.NOT_A_SOCKET`) and leaves the path in place.

### Rationale

File permissions are the only access control on the default transport, so a
socket that other users can open would expose the daemon to them. A leftover
socket file would make every restart after a crash fail with "address in
use". Replacing it is safe only after acquiring ownership scoped to the
endpoint itself. An instance-root lock is insufficient because two distinct
instance roots may resolve to the same overridden socket path.

### Success Criteria

1. A test (`#[cfg(unix)]`, `--features server`) binds a UDS endpoint in a
   tempdir, reads the socket file's metadata, and asserts
   `mode & 0o077 == 0`.
2. A test (`#[cfg(unix)]`, `--features server`) creates a stale socket file
   by binding a `std::os::unix::net::UnixListener` at a tempdir path and
   dropping it without removing the file, then calls the crate's bind on the
   same path and asserts `Ok`.
3. The same test then serves a router on the new listener and asserts a
   request over the socket gets status 200.
4. A first listener binds a UDS path. A second bind of that same path fails
   without unlinking it; a request still reaches the first listener. Dropping
   the failed result cannot remove the first listener's socket.
5. `cargo doc -p sc-transport --features server` states the endpoint-lock
   path, retention lifetime, stale-file replacement, and cleanup rule.
6. Inspection finds no connect probe or process check before stale-file
   removal, and proves the endpoint lock is acquired first and retained by
   `Listener`; no path deletes the endpoint-lock file.

---

## REQ-TRN-0005: Typed HTTP client `Client` built on reqwest

**Status:** Active  
**Version:** 2.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

In the design sketch the client is used as:

```rust
let client = sc_transport::Client::new(endpoint)?;
let widget: Envelope<Widget> =
    client.post("/ops/widget.create", &CreateWidget { name }).await?;
```

The constructor signature is
`Client::new(endpoint: Endpoint) -> Result<Client, TransportError>`.
It stores the endpoint and builds the reqwest client
([REQ-TRN-0008](requirements.md)). It does not take an application name. The endpoint argument is the value
returned by the endpoint resolver of [REQ-TRN-0001](requirements.md).
`DaemonNotRunning` carries no suggested action
([REQ-TRN-0006](requirements.md)). It does not contact the daemon. An
unreachable daemon is first reported by `get` or `post`
([REQ-TRN-0009](requirements.md)). Connect timeout and request timeout are
each two seconds by default. `Client::with_request_timeout` replaces the
request timeout ([REQ-TRN-0007](requirements.md)).
`Client::new_with_test_timeouts`, behind the `test-hooks` feature, sets both
timeouts for tests ([REQ-TRN-0014](requirements.md)).
`Client::with_header` sets default headers ([REQ-TRN-0013](requirements.md)).
`Client::new` stays the handoff constructor. On a non-Unix target, `Client::new` with a UDS
endpoint returns `TransportError::Request`. The resolver may still return
that UDS endpoint.

2026-12-20 (2.0.0): the request timeout is no longer fixed; the caller may
replace it with `Client::with_request_timeout` (owner ruling, decision
run-phase-j.245). The reqwest build moved to [REQ-TRN-0008](requirements.md),
`get` and `post` to [REQ-TRN-0009](requirements.md), and the independence
obligations to [REQ-TRN-0010](requirements.md), each with its acceptance
criteria, so each record holds at most four statements. The statement that
`Client::new` does not read `SC_ENDPOINT`, configuration or the instance root
is dropped as covered by the endpoint-resolution prohibition, whose defined
term names those three sources.

**MUST statements:**

- The crate `sc-transport` MUST expose, in its default build (no cargo features), a public HTTP client type.
- `Client::new(endpoint)` MUST take an endpoint (a UDS path or a TCP address) and nothing else.

**MUST NOT statements:**

- `Client::new` MUST NOT perform any endpoint resolution of its own.

### Rationale

This is the whole client a CLI needs: one constructor call and one call per
operation ([REQ-TRN-0009](requirements.md)). Taking a resolved endpoint keeps
endpoint logic in one resolver ([REQ-TRN-0001](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] The client compiles with default features: `cargo build -p sc-transport` (no `--features`) succeeds, and `cargo doc -p sc-transport` for that build lists the client type with its `new`, `get` and `post` methods.

### Dependencies

**Related:**

- [REQ-TRN-0007](requirements.md)
- [REQ-TRN-0008](requirements.md)
- [REQ-TRN-0009](requirements.md)
- [REQ-TRN-0010](requirements.md)

---

## REQ-TRN-0006: Typed error `DaemonNotRunning` (`DAEMON.NOT_RUNNING`)

**Status:** Active  
**Version:** 2.1.1
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `TransportError` is the enum
that the `sc_error::error_codes!` invocation of `sc-transport` declares
([NFR-TRN-0004](requirements.md)), and `DaemonNotRunning` is its variant with
the wire code `DAEMON.NOT_RUNNING`. The variant carries the endpoint; the
cause is the source of the `sc_error::Error` (ruling pyr R1,
[ADR-TRN-0001](architecture.md)); its remediation is the hint declared with the code. It has no
`AppName`, no `sc_observability_types::ErrorCode` and no `Remediation`. This
crate does not name `daemon start`. The error reaches a caller in another
crate as `sc_error::Error` through `?`, with no conversion code
([ADR-RUN-0006](../architecture.md)).

Connect timeout and request timeout are each two seconds by default.
`Client::with_request_timeout` replaces the request timeout
([REQ-TRN-0007](requirements.md)), and the `test-hooks` constructor
`Client::new_with_test_timeouts` sets both ([REQ-TRN-0014](requirements.md)).
A timeout is `TransportError::TimedOut` (`TRANSPORT.TIMED_OUT`). A client
failure that is neither a down-daemon failure, nor a timeout, nor a decode
failure ([REQ-TRN-0018](requirements.md)) is `TransportError::Request`
(`TRANSPORT.REQUEST`). A UDS path that is a directory is `Request`. The
client only reports ([REQ-TRN-0017](requirements.md)).

The inventory of every `TransportError` variant is the error-inventory
table in [ADR-TRN-0001](architecture.md). [ADR-TRN-0003](architecture.md)
records the same table as the decision for `DaemonNotRunning`.

2026-12-20 (2.0.0): the report-only obligation moved to
[REQ-TRN-0017](requirements.md) and the decode failure to
[REQ-TRN-0018](requirements.md), so each record holds at most four
statements (ruling run-phase-j.246.11).

**MUST statements:**

- The error enum `TransportError` of the crate `sc-transport` MUST have a variant `DaemonNotRunning` whose wire code is `DAEMON.NOT_RUNNING`.
- On a down-daemon failure, the first `get` or `post` of the client MUST return an error whose code is `DAEMON.NOT_RUNNING`.
- That error MUST carry the down-daemon fields.

### Rationale

The daemon being down is the most common CLI failure. It must be told apart
from every other failure so that an agent or a person can branch on the
stable code `DAEMON.NOT_RUNNING`. The code is declared once in this crate's
`sc_error::error_codes!` invocation and the error passes to the CLI as
`sc_error::Error` through `?`, so no crate converts it and this crate still
depends on neither `sc-observability-types` nor `sc-command` (ANC-002).

Under `--json`, a `TransportError` returned while a chosen operation runs,
`DAEMON.NOT_RUNNING` or any other variant, is an operation failure that the
CLI prints as a failure envelope on stdout ([REQ-RUN-0202](../requirements.md)).
Only an error raised before an operation is chosen goes to stderr, as the bare
sc-error/1 document that `sc-error-cli` renders
([REQ-SEC-0003](../sc-error-cli/requirements.md)) (D39). Callers recognise a
down daemon by the generated code or variant, not by the string
([REQ-TRN-0019](requirements.md), D40).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test on Unix constructs the client against a UDS path in a tempdir where no file exists and asserts the first `Err` returned by `get` is `TransportError::DaemonNotRunning`.
- [ ] A test on Unix does the same against a stale socket file (a listener bound and dropped without removing the file) and asserts `DaemonNotRunning`.
- [ ] A test binds `127.0.0.1:0`, records the port, closes the listener, calls the client against that port, and asserts `DaemonNotRunning`.
- [ ] Each of those three tests asserts the wire string of the error's code equals `DAEMON.NOT_RUNNING`, the endpoint equals the endpoint passed to `Client::new`, and the cause is present.
- [ ] A same-crate unit test matches `DaemonNotRunning` exhaustively on `endpoint`. The error carries no application name.
- [ ] A test calls the client against a route that never responds and asserts `TimedOut`.

### Related Documents

- [REQ-TRN-0017](requirements.md): the client only reports a down daemon.
- [REQ-TRN-0018](requirements.md): the decode failure `ResponseDecode`.
- [REQ-TRN-0019](requirements.md): callers recognise a down daemon by its code, not its string.
- [REQ-TRN-0005](requirements.md): the client.

---

## REQ-TRN-0017: Report-only client: no daemon start, process spawn or retry

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split from REQ-TRN-0006 1.x point 3. Phase A's generated CLI is report-only.
Deferred [REQ-RUN-0206](../requirements.md) preserves a possible later
optional auto-start layer outside this transport boundary.

**MUST NOT statements:**

- The `Client` MUST NOT start the daemon.
- The `Client` MUST NOT spawn any process.
- The `Client` MUST NOT retry a failed connection in order to wait for a daemon.

### Rationale

The `Client` only reports a down daemon as `DaemonNotRunning`
([REQ-TRN-0006](requirements.md)); any later optional auto-start layer under
deferred [REQ-RUN-0206](../requirements.md) would act outside this boundary.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-transport/src` finds no use of `std::process::Command` or `tokio::process`.
- [ ] A test against a UDS path where no file exists asserts the first `get` returns `DaemonNotRunning` and the path still does not exist afterwards.

### Related Documents

- [REQ-TRN-0006](requirements.md): the down-daemon signal.
- [REQ-TRN-0018](requirements.md): the decode failure.

---

## REQ-TRN-0018: Undecodable response body is `ResponseDecode` (`TRANSPORT.RESPONSE_DECODE`)

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `TransportError`
is generated by `sc_error::error_codes!`, whose variants hold plain values
only; the deserialisation error is the `sc_error::Error` source instead of a
`cause` field.

Split from REQ-TRN-0006 1.x point 4. A body that deserialises as `T` is
`Ok(T)` for every HTTP status ([REQ-TRN-0009](requirements.md)).

**MUST statements:**

- When a response body cannot be deserialised into the requested type, `get` and `post` MUST return `TransportError::ResponseDecode` with the code `TRANSPORT.RESPONSE_DECODE`.
- `TransportError::ResponseDecode` MUST carry the decode-failure fields.
- `body_preview` MUST be built from at most the first 512 bytes of the response body.
- `body_preview` MUST decode those bytes as lossy UTF-8.

### Rationale

A decode failure means the daemon answered, so it must not look like a down
daemon ([REQ-TRN-0006](requirements.md)). The status, cause and a bounded
preview let a caller report what came back without holding an unbounded body.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `get::<Resp>` on a route that returns the body `not json` and asserts `ResponseDecode` whose code is `TRANSPORT.RESPONSE_DECODE` and whose `body_preview` contains that body.
- [ ] A unit test of the preview builds it from 600 bytes of `a` and asserts it equals 512 `a` followed by `...` (the truncation marker), and builds it from the byte `0xff` and asserts `\u{FFFD}` (`crates/sc-transport/src/client.rs`).

### Related Documents

- [REQ-TRN-0006](requirements.md): the down-daemon signal.
- [REQ-TRN-0017](requirements.md): the report-only client.
- [REQ-TRN-0009](requirements.md): decoding at every status.

---

## REQ-TRN-0019: Callers recognise a down daemon by the generated `TransportError` code, not the string

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Added 2026-12-27 (owner, phase-m, D40). REQ-TRN-0006 already holds three
statements, so this obligation has its own record. The definition site of
`DAEMON.NOT_RUNNING`, the `sc_error::error_codes!` invocation in
`crates/sc-transport`, is exempt. Tests in those trees are caller code too: a
test that asserts an error's code, such as the down-daemon tests of
[ADR-RUN-0201](../architecture.md) and [REQ-DSK-0001](../sc-runtime-desktop/requirements.md),
compares it with the generated code, not with the literal.

**MUST statements:**

- Caller code that checks whether an error is a down daemon MUST identify it by the `TransportError::DaemonNotRunning` variant or by its generated code.

**MUST NOT statements:**

- Caller code MUST NOT compare a value with the string literal `"DAEMON.NOT_RUNNING"`.

### Rationale

The code string is declared once, in `sc-transport`'s
`sc_error::error_codes!` invocation ([REQ-TRN-0006](requirements.md)). A
caller that repeats the string would keep compiling if the code were renamed
and silently stop recognising a down daemon; matching the generated variant
or code makes that rename a compile error.

### Success Criteria

**Acceptance Criteria:**

- [ ] A source search of `crates/sc-command`, `crates/sc-runtime-desktop` and `template/` for the string `"DAEMON.NOT_RUNNING"` finds no comparison with it (`==`, `!=`, `matches!` or a `match` arm); the definition site in `crates/sc-transport` is exempt.

### Related Documents

- [REQ-TRN-0006](requirements.md): the down-daemon error and its code.
- [ADR-TRN-0003](architecture.md): transport errors pass on as `sc_error::Error`.

---

## REQ-TRN-0007: Published handler deadline and client request timeout

**Status:** Active  
**Version:** 1.0.1  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

**MUST statements:**

- The crate `sc-transport` MUST export the public constant `sc_transport::HANDLER_TIMEOUT` of type `std::time::Duration` with the value 30 seconds.
- `Client::with_request_timeout(timeout)` MUST return a client whose request timeout is `timeout`.
- A client returned by `Client::new` MUST have a request timeout of two seconds.

### Rationale

Values that cross the daemon/client boundary are published, typed contracts (owner ruling, 2026-12-20, decision run-phase-j.245). The daemon's router sets its handler deadline from `sc_transport::HANDLER_TIMEOUT` ([REQ-RT-0027](../sc-runtime/staging/REQ-RT-0027/requirements.md)), and a client such as the desktop bridge passes the constant plus a private margin to `Client::with_request_timeout` ([REQ-DSK-0004](../sc-runtime-desktop/requirements.md)), so the daemon's timeout envelope arrives before the client gives up. `Client::new` keeps the two-second default ([REQ-TRN-0005](requirements.md)), so existing callers see no change.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test asserts `sc_transport::HANDLER_TIMEOUT == std::time::Duration::from_secs(30)`.
- [ ] A test reads the request timeout of a client returned by `Client::new` and asserts two seconds.
- [ ] A test calls `with_request_timeout(sc_transport::HANDLER_TIMEOUT)` on a client returned by `Client::new`, reads the request timeout of the returned client and asserts 30 seconds.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-RT-0027](../sc-runtime/staging/REQ-RT-0027/requirements.md)

---

## REQ-TRN-0008: `Client` built on reqwest 0.13

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

The UDS base URL is `http://localhost`. Split from
[REQ-TRN-0005](requirements.md) on 2026-12-20.

**MUST statements:**

- `Client::new` MUST build a `reqwest::Client` (reqwest 0.13).
- For a UDS endpoint, `Client::new` MUST configure that `reqwest::Client` with `reqwest::ClientBuilder::unix_socket(path)`.
- For a TCP endpoint, the client MUST use the base URL `http://<ip>:<port>`.

### Rationale

Building on `reqwest` gives one well-known HTTP client for both transports
with no extra crate ([ADR-TRN-0001](architecture.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-transport/src` finds a call to `ClientBuilder::unix_socket`.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0009](requirements.md)

---

## REQ-TRN-0009: `Client` `get` and `post`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Both return `Result<T, TransportError>`, a rule owned by
[NFR-TRN-0004](requirements.md). `post` is in [REQ-TRN-0011](requirements.md). A body that is `T` is `Ok(T)`. Split from [REQ-TRN-0005](requirements.md)
on 2026-12-20.

**MUST statements:**

- `get(path)` MUST send an HTTP `GET` to `path` on the client's endpoint.
- `get` MUST be `async`.
- `get` and `post` MUST deserialise the JSON response body into the caller-chosen type `T`, for any `T: serde::de::DeserializeOwned`, for every HTTP status, including non-2xx.

### Rationale

One call per operation is all a CLI needs after the constructor
([REQ-TRN-0005](requirements.md)). Decoding at every status lets the caller's
`T` carry failure responses too.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `get` on a route that returns a fixed JSON document and asserts the deserialised value, over UDS and over TCP.
- [ ] A test calls `get::<Resp>` on a route that returns the body `not json` and asserts an `Err` whose variant is not `DaemonNotRunning`.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0008](requirements.md)
- [REQ-TRN-0010](requirements.md)
- [REQ-TRN-0011](requirements.md)

---

## REQ-TRN-0010: `sc-transport` independent of response types

**Status:** Active  
**Version:** 1.1.0
**Created:** 2026-12-20  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002, ANC-003): `OpError` is gone; the
envelope's error is sc-error's document, which this crate does not name either.

The caller chooses `T`. Every failure is a `TransportError` or
`sc_error::Error` value ([NFR-TRN-0004](requirements.md)). No method
of the client panics; [NFR-TRN-0004](requirements.md) owns that rule for
every public function and method of the crate. Split
from [REQ-TRN-0005](requirements.md) on 2026-12-20.

**MUST NOT statements:**

- The crate `sc-transport` MUST NOT depend on any concrete response type such as `Envelope<T>`.

### Rationale

Being generic over `T` keeps `sc-transport` free of any dependency on
`sc-command`, where the response envelope lives; the two crates must stay
independent so either can be used alone ([ADR-TRN-0003](architecture.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-transport/src` finds no mention of `Envelope`, `ErrorDocument` or `ScError`.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0009](requirements.md)

---

## REQ-TRN-0011: `Client::post` sends a JSON body

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Split from [REQ-TRN-0005](requirements.md) through
[REQ-TRN-0009](requirements.md) on 2026-12-20. `post` decodes its response as
[REQ-TRN-0009](requirements.md) says.

**MUST statements:**

- `post(path, &body)` MUST send an HTTP `POST` to `path`.
- `post` MUST be `async`.
- The request body of `post` MUST be `body` serialised as JSON, for any `B: serde::Serialize`.

### Rationale

One call per operation is all a CLI needs after the constructor
([REQ-TRN-0005](requirements.md)); an operation's input goes as a JSON body.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test on Unix starts an HTTP server on a UDS path in a tempdir with a `POST` route that echoes a JSON struct, calls `Client::new` with that endpoint, calls `post` with a test struct `Req { name: String }`, and asserts the returned test struct `Resp` has the expected field values.
- [ ] The same test over TCP on `127.0.0.1` with an ephemeral port.

### Dependencies

**Related:**

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0009](requirements.md)

---

## REQ-TRN-0012: `AppName` conversion through `TryFrom`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

`AppName` implements `TryFrom<&str>` and `TryFrom<String>`, each with
`Error = TransportError`. Both delegate to `AppName::new`.

**MUST statements:**

- For every name that `AppName::new` accepts, `AppName::try_from` MUST return an `AppName` equal to the one `AppName::new` returns for that name.
- For every name that `AppName::new` rejects, `AppName::try_from` MUST return `TransportError::InvalidName` with the code `APP.INVALID_NAME`.

### Rationale

Callers that hold a `&str` or `String` can use `?` with `try_from` or
`try_into` and get the same validation as `AppName::new`, so there is still one
validation site and one error.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each accepted name of the shared `AppName` test vectors, a test asserts that `AppName::try_from` on the `&str` and on the `String` equals `AppName::new` (`crates/sc-transport/tests/app_name.rs` covers the `&str` case).
- [ ] For each rejected name of those vectors, a test asserts that `AppName::try_from` on the `&str` and on the `String` returns `TransportError::InvalidName` whose code is `APP.INVALID_NAME`.

### Related Documents

- [REQ-TRN-0001](requirements.md): `AppName` is an input of endpoint resolution.

---

## REQ-TRN-0013: Default request headers through `Client::with_header`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

The signature is
`Client::with_header(self, name: &'static str, value: &str) -> Result<Client, TransportError>`.
It is available in the default build.

**MUST statements:**

- After `with_header(name, value)` returns a `Client`, every `get` and `post` request that `Client` sends MUST carry the header `name` with the value `value`.
- When `with_header` is called again with a header name the `Client` already holds, later requests MUST carry only the newest value for that name.
- When `name` is not a valid HTTP header name or `value` is not a valid HTTP header value, `with_header` MUST return `TransportError::Request` with the code `TRANSPORT.REQUEST`.

### Rationale

The generated CLI sends a correlation id as `x-request-id` on every request
(`template/crates/cli/src/lib.rs`), so the client needs one place to set a
header for all later requests. Invalid input is a typed error because the
crate does not panic ([NFR-TRN-0004](requirements.md)).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test sets `X-Request-Id: test-123` with `with_header`, sends `get` to a TCP server, and asserts the received request has the line `x-request-id: test-123` (`crates/sc-transport/tests/client.rs`).
- [ ] A test calls `with_header` with the names `""`, `bad name` and `bad\nname`, and with the value `bad\nvalue`, and asserts each returns `TransportError::Request` whose code is `TRANSPORT.REQUEST` (`crates/sc-transport/tests/client.rs`).
- [ ] A test calls `with_header` twice with the same name and two values, sends one request, and asserts the received request carries only the second value.

### Related Documents

- [REQ-TRN-0005](requirements.md): the client `Client`.
- [NFR-TRN-0004](requirements.md): failures are `TransportError` values.

---

## REQ-TRN-0014: Test-only client timeouts through `Client::new_with_test_timeouts`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

The signature is
`Client::new_with_test_timeouts(endpoint: Endpoint, connect: Duration, request: Duration) -> Result<Client, TransportError>`.

**MUST statements:**

- The `Client` returned by `Client::new_with_test_timeouts(endpoint, connect, request)` MUST use `connect` as its connect timeout.
- The `Client` returned by `Client::new_with_test_timeouts(endpoint, connect, request)` MUST use `request` as its request timeout.
- Apart from those two timeouts, `Client::new_with_test_timeouts(endpoint, connect, request)` MUST behave as `Client::new(endpoint)`.

**MUST NOT statements:**

- A build of `sc-transport` without its `test-hooks` feature MUST NOT contain `Client::new_with_test_timeouts`.

### Rationale

Integration tests need a client whose timeouts match their own hang guard or
start-up budget instead of the fixed two-second defaults. `sc-runtime` enables
`sc-transport/test-hooks` from its `test-util` feature for the probe client in
`crates/sc-runtime/src/testing.rs`. Keeping the constructor behind
`test-hooks` keeps it out of the default public surface.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo doc -p sc-transport` with default features does not list `Client::new_with_test_timeouts`, and with `--features test-hooks` lists it.
- [ ] A test builds a client with `new_with_test_timeouts` and a short request timeout, calls a route that never responds, and asserts `TransportError::TimedOut`.
- [ ] A test asserts that `new_with_test_timeouts` and `Client::new` return the same error variant for the same unsupported endpoint.

### Related Documents

- [REQ-TRN-0005](requirements.md): `Client::new` and its default timeouts.

---

## REQ-TRN-0015: Listener associated types `ListenerAddr` and `ListenerStream`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Behind the `server` feature, `Listener` implements `axum::serve::Listener`
with `type Io = Box<dyn ListenerStream>` and `type Addr = ListenerAddr`.
`ListenerStream` is a trait for any `AsyncRead + AsyncWrite + Send + Unpin`
stream. `ListenerAddr` is a `#[non_exhaustive]` enum with the variants
`Tcp(std::net::SocketAddr)` and, on Unix, `Unix(tokio::net::unix::SocketAddr)`.

**MUST statements:**

- The listener associated types MUST be marked `#[doc(hidden)]`.
- When `Listener` is bound to a TCP endpoint, it MUST report each accepted connection's address as `ListenerAddr::Tcp`.
- When `Listener` is bound to a UDS endpoint, it MUST report each accepted connection's address as `ListenerAddr::Unix`.

**MUST NOT statements:**

- The crate root of `sc-transport` MUST NOT re-export the listener associated types.

### Rationale

`axum::serve` needs public stream and address types from the listener, but
callers only pass a `Listener` to `axum::serve` and read its address through
`Listener::local_endpoint`. Keeping the two types hidden and out of the crate
root keeps them out of the facade, so they can change without a breaking
change to the documented API.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of `crates/sc-transport/src/lib.rs` finds no `pub use` of `ListenerAddr` or `ListenerStream`, and `cargo doc -p sc-transport --features server` lists neither.
- [ ] A test binds a TCP endpoint and a UDS endpoint, accepts one connection on each through `axum::serve::Listener::accept`, and asserts the address variant is `Tcp` and `Unix` respectively.

### Related Documents

- [REQ-TRN-0003](requirements.md): UDS and TCP listener binding behind `server`.

---

## REQ-TRN-0016: Test-only request expiry through `Client::get_with_test_expiry`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-20  
**Last Updated:** 2026-12-20  
**Owner:** sc-runtime maintainers  

### Requirement Statement

The signature is
`Client::get_with_test_expiry<T: DeserializeOwned>(&self, path: &str, expiry: impl Future<Output = ()>) -> Result<T, TransportError>`.
It sends `GET path` like `get`, but the test-supplied `expiry` future ends the
request instead of the client's request timeout.

**MUST statements:**

- When `expiry` completes before the response is decoded, `get_with_test_expiry` MUST return `TransportError::TimedOut`.
- When the response is decoded before `expiry` completes, `get_with_test_expiry` MUST return the same value or error that `get` returns for that response.

**MUST NOT statements:**

- `get_with_test_expiry` MUST NOT apply the client's request timeout.
- A build of `sc-transport` without its `test-hooks` feature MUST NOT contain `Client::get_with_test_expiry`.

### Rationale

A test controls when the request expires, for example with a future it
completes itself, so a timeout test does not depend on wall-clock timing.
Keeping the method behind `test-hooks` keeps it out of the default public
surface.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `get_with_test_expiry` on a route that never responds with an `expiry` future the test completes, and asserts `TransportError::TimedOut` (`crates/sc-transport/tests/client.rs`).
- [ ] A test calls `get_with_test_expiry` on a route that answers at once with a pending `expiry`, and asserts the decoded value.
- [ ] `cargo doc -p sc-transport` with default features does not list `get_with_test_expiry`, and with `--features test-hooks` lists it.

### Related Documents

- [REQ-TRN-0014](requirements.md): the other `test-hooks` client item.
- [REQ-TRN-0007](requirements.md): the client request timeout.

---

## REQ-TRN-0020: `Client::get_lines` streams the response body as lines

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

### Requirement Statement

Added 2026-12-31 (owner, phase-n, decision D49; fix .43). `Client::get_lines(path)` sends an HTTP `GET` to `path` on the client's endpoint, like `get` ([REQ-TRN-0009](requirements.md)), but does not decode the body as one JSON document. The stream type comes from `futures` ([NFR-TRN-0001](requirements.md)). The line cap is 1 MiB, that is 1,048,576 bytes: a line of exactly 1,048,576 bytes is accepted. This record does not yet name the `TransportError` variant of an over-long line, because no code for fix .43 exists at the time of writing.

**MUST statements:**

- `Client::get_lines` MUST return the response body as a stream of lines.
- When the response status is not 2xx, `get_lines` MUST return `TransportError::ResponseDecode` carrying the status and a body preview.
- When a line of the response body is longer than 1,048,576 bytes, the stream returned by `get_lines` MUST yield an `Err` of `TransportError`.

**MUST NOT statements:**

- `get_lines` MUST NOT apply a timeout to the whole response body.

### Rationale

A streamed body can be long-lived, so a whole-body timeout would cut off a healthy stream; the line cap bounds the memory one line can take instead. A non-2xx answer reuses the decode-failure report of [REQ-TRN-0018](requirements.md) so a caller sees the status and a bounded preview.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test calls `get_lines` on a route that returns three newline-separated lines and asserts the stream yields those three lines in order.
- [ ] A test calls `get_lines` on a route that sends lines slower than the client's request timeout, for longer in total than that timeout, and asserts every line arrives.
- [ ] A test calls `get_lines` on a route that returns status 500 with a short body and asserts `ResponseDecode` with status 500 and a `body_preview` containing that body.
- [ ] A test streams one line of 1,048,576 bytes and asserts it is yielded, then one line of 1,048,577 bytes and asserts the stream yields an `Err`.

### Dependencies

**Related:**

- [REQ-TRN-0009](requirements.md)
- [REQ-TRN-0018](requirements.md)
- [NFR-TRN-0001](requirements.md)

---

## NFR-TRN-0001: `sc-transport` direct dependencies, with and without `server`

**Status:** Active  
**Version:** 2.1.0
**Created:** 2026-09-19
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D25): the `server` feature gating
of axum moved to [NFR-TRN-0007](requirements.md) and the two test builds to
[NFR-TRN-0008](requirements.md). `sc-error` is added (ANC-002, ANC-004).

This item owns the list of third-party crates `sc-transport` may depend on.
[REQ-RUN-0005](../requirements.md) owns the workspace-internal and forbidden
edges. `tokio` and `reqwest` are stated by the sc-runtime design; `serde`
follows from the client's `Serialize` and `DeserializeOwned` bounds
([REQ-TRN-0005](requirements.md)) and the `Deserialize` configuration type
([REQ-TRN-0001](requirements.md)); `serde_json` decodes a buffered body so
`ResponseDecode` keeps `body_preview`; `sc-error` declares `TransportError`
with `sc_error::error_codes!`; `futures` supplies the line stream that
`Client::get_lines` returns ([REQ-TRN-0020](requirements.md)). The list does
not name `sc-observability-types`.

Amended 2026-12-31 (owner, phase-n, decision D49; fix .43): `futures` is
added. Like the other entries it states a minimum version only, with no upper
bound and no exact pin ([REQ-RUN-0002](../requirements.md)).

**MUST statements:**

- With default features, the direct non-dev dependencies of `sc-transport` MUST be exactly `tokio`, `reqwest`, `serde`, `serde_json`, `sc-error` and `futures`.
- With the `server` feature, the direct non-dev dependencies of `sc-transport` MUST be exactly those six crates plus `axum`.
- `crates/sc-transport/Cargo.toml` MUST declare `futures` with the minimum version `0.3`, `default-features = false` and the `std` feature as its only feature.

### Rationale

The CLI of a generated project links this crate, and a CLI binary must link
none of axum, rmcp or sqlx ([NFR-RUN-0001](../requirements.md)). A fixed list
keeps that binary small and makes any new dependency a reviewed change.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-transport -e normal --depth 1 --prefix none` prints, after the first line, exactly six lines, beginning with `futures `, `reqwest `, `sc-error `, `serde `, `serde_json ` and `tokio `.
- [ ] The same command with `--features server` prints, after the first line, exactly seven lines, beginning with `axum `, `futures `, `reqwest `, `sc-error `, `serde `, `serde_json ` and `tokio `.
- [ ] Inspection of `crates/sc-transport/Cargo.toml` finds `futures = { version = "0.3", default-features = false, features = ["std"] }` under `[dependencies]`.

---

## NFR-TRN-0007: The `server` feature of `sc-transport` gates axum and listener binding

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Split 2026-12-27 from [NFR-TRN-0001](requirements.md) items 1, 2, 3, 6 and 7
(owner, phase-m, decision D25). Cargo unifies features across one build, so
under `cargo build --workspace` this crate is compiled with `server`; the
criteria are run with `-p sc-transport`, and whether workspace builds are
exempt is owned by [NFR-RUN-0001](../requirements.md).

**MUST statements:**

- `crates/sc-transport/Cargo.toml` MUST declare `axum` as an optional dependency that only the `server` feature enables.
- Listener-binding code of `sc-transport` MUST be compiled only under `#[cfg(feature = "server")]`.

**MUST NOT statements:**

- The `default` feature list of `sc-transport` MUST NOT contain `server`.
- The default build of `sc-transport` MUST NOT have `axum` anywhere in its normal dependency tree.

### Rationale

Listener binding needs axum, and a CLI that links the client must not link
the daemon's stack, which would multiply its build time and binary size.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo tree -p sc-transport -e normal --prefix none` prints no line beginning with `axum `.
- [ ] `cargo tree -p sc-transport -e normal --prefix none --features server` prints a line beginning with `axum `.
- [ ] `Cargo.toml` inspection: `default` does not list `server`; `axum` has `optional = true` and is listed only in the `server` feature.
- [ ] `cargo build -p sc-transport` succeeds and `sc_transport::bind` is absent from its documentation.

---

## NFR-TRN-0008: `sc-transport` is tested with and without `server`

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Split 2026-12-27 from [NFR-TRN-0001](requirements.md) (owner, phase-m,
decision D25). `cargo test --workspace` alone builds this crate only with
`server` enabled ([REQ-RUN-0004](../requirements.md)).

**MUST statements:**

- `cargo test -p sc-transport` MUST pass.
- `cargo test -p sc-transport --features server` MUST pass.
- `just test` MUST run `cargo test -p sc-transport`.
- `just test` MUST run `cargo test -p sc-transport --features server`.

### Rationale

A default-feature build is what a CLI links, and a workspace build never
compiles it, so only an explicit run catches code that breaks without
`server`.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo test -p sc-transport` passes, run by `just test`.
- [ ] `cargo test -p sc-transport --features server` passes, run by `just test`.

---

## NFR-TRN-0002: No `hyperlocal`, custom connector or hand-written HTTP

**Status:** Active  

### Requirement Statement

The crate `sc-transport` MUST make every client HTTP request, over UDS and
over TCP, through `reqwest` 0.13. For UDS it MUST use
`reqwest::ClientBuilder::unix_socket(path)`.

The crate MUST NOT depend on `hyperlocal`. It MUST NOT implement its own
hyper or tower connector (for example a type implementing
`tower::Service<Uri>` or hyper-util's `Connect`). It MUST NOT write or parse
HTTP messages on a raw `UnixStream` or `TcpStream`.

### Rationale

Since reqwest 0.13, `ClientBuilder::unix_socket` sends HTTP over a Unix
socket with no extra crate. An earlier draft of the project assumed
`hyperlocal` or a custom connector was needed; that was factually wrong.
Standard crates used the documented way mean less code to own and review.

### Success Criteria

1. `cargo tree -p sc-transport -e normal --prefix none` and the same command
   with `--features server` each print no line beginning with `hyperlocal `
   (the name followed by a space).
2. `crates/sc-transport/Cargo.toml` declares `reqwest` with version
   requirement `0.13`.
3. Inspection of `crates/sc-transport/src` finds a call to `unix_socket(`,
   no `impl` of a hyper or tower connector trait, and no code that writes an
   HTTP request line (such as `"GET "` or `"HTTP/1.1"`) to a stream.

---

## NFR-TRN-0003: `sc-transport` depends on no other workspace crate

**Status:** Active  
**Version:** 1.3.0
**Created:** 2026-09-19  
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers  

### Requirement Statement

Forbidden-crate table:

| Forbidden crate | What it is |
|---|---|
| `sc-config` | library crate of this workspace |
| `sc-command` | library crate of this workspace |
| `sc-runtime` | library crate of this workspace |
| `sc-runtime-db-sqlite` | rusqlite write actor |
| `sc-runtime-db-sqlx` | sqlx storage adapter |
| `sc-storage` | storage contract crate |
| `sc-cron` | SQLite-backed cron |
| `sc-observability` | the SC logging and telemetry crate |
| `sc-observability-otlp` | its OpenTelemetry export crate |
| `sc-observability-types` | its error-code crate |

The list is owned by [REQ-RUN-0005](../requirements.md), which states the
workspace-internal and forbidden edges of all four crates; this item applies
it to `sc-transport`.

The crate's boundary manifest under the repository directory
`boundaries/sc-transport/` is a TOML file. Sprint a-3 lints it as a
single-crate workspace (`sc-lint lint sc-boundary --root crates/sc-transport`).
sc-lint 0.8.0 lists a `forbidden_edges` target only when that target is a
workspace member of the lint tree, and it exits 3 for a name absent from
the workspace and from the cargo resolve
([REQ-RUN-0005](../requirements.md)). The root workspace includes
`sc-runtime-db-sqlite`, so `boundaries/sc-transport/sc-transport.toml` lists
`sc-transport -> sc-runtime-db-sqlite`. Other workspace-member edges from the
table above are listed when those targets are members of the lint tree.
`sc-cron` is not a member during sprint `b-1`, so it is not a
`forbidden_edges` entry yet. Crates.io names stay on the `cargo tree` check:
no line begins with `sc-config `, `sc-command `, `sc-runtime `,
`sc-runtime-db-sqlite `, `sc-runtime-db-sqlx `, `sc-storage `, `sc-cron `, `sc-observability `,
`sc-observability-types `, or `sc-observability-otlp ` (each name followed
by a space).

`allowed_dependents` is `sc-runtime-desktop` and `sc-runtime`. a-5 added
`sc-runtime` once the four-crate workspace existed. Naming it before it was a workspace member
would make sc-lint 0.8.0 exit 3.

Amended 2026-12-27 (owner, phase-m, ANC-004): `sc-error` is added to
`allowed_dependencies`. It is a crates.io crate, not a crate of this
workspace. The forbidden-crate table gains `sc-runtime-db-sqlx` and
`sc-storage`, so that it is identical to the `sc-transport` row of
REQ-RUN-0005, as the MUST statement below requires.

Amended 2026-12-31 (owner, phase-n, decision D49; fix .43): `futures`
(minimum version 0.3, default features off, `std` feature only;
[NFR-TRN-0001](requirements.md)) is added to `allowed_dependencies` for
`Client::get_lines`. It is a crates.io crate, not a crate of this workspace.

`allowed_dependencies` for the default build is `tokio`, `reqwest`, `serde`,
`serde_json`, `sc-error` and `futures`. `axum` is absent from that list because the manifest has no
feature key; [NFR-TRN-0007](requirements.md) checks it with `cargo tree`.
`sc-lint-boundary` checks inter-crate edges and the public facade list only.

**MUST statements:**

- The forbidden-crate table MUST stay identical to the `sc-transport` forbidden list in REQ-RUN-0005.

**MUST NOT statements:**

- `crates/sc-transport/Cargo.toml` MUST NOT list a crate from the forbidden-crate table under `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]` or any target-specific dependency table, with any feature set.

### Rationale

Each of the four crates must build and test on its own and be usable without
the other three or the template ([REQ-RUN-0002](../requirements.md)), so any
of them can be used by programs that are not sc-runtime daemons or move to
its own repository later. The three standalone crates `sc-config`,
`sc-transport` and `sc-command` have no dependency edges among them; only
`sc-runtime` knows the others ([ADR-RUN-0003](../architecture.md)).
`sc-observability` is forbidden because observability is not wrapped: a
project's `main.rs` initialises it directly and no library crate of this
workspace depends on it ([ADR-RUN-0004](../architecture.md)).

### Success Criteria

1. `cargo tree -p sc-transport -e normal --prefix none` and the same command
   with `--features server` each print no line beginning with `sc-config `,
   `sc-command `, `sc-runtime `, `sc-runtime-db-sqlite `,
   `sc-runtime-db-sqlx `, `sc-storage `, `sc-cron `,
   `sc-observability `, `sc-observability-types `, or
   `sc-observability-otlp ` (each name followed by a space).
2. Inspection of `crates/sc-transport/Cargo.toml` finds none of those names
   as a key in `[dependencies]`, `[dev-dependencies]`,
   `[build-dependencies]`, or a `[target.*]` dependency table.
3. A TOML manifest file exists under `boundaries/sc-transport/`. Its
   `forbidden_edges` list records the workspace-member edges
   [REQ-RUN-0005](../requirements.md) requires for `sc-transport` that are
   members of the lint tree, including `sc-transport -> sc-runtime-db-sqlite`.
   `sc-cron` is omitted until it is a workspace member, because sc-lint 0.8.0
   exits 3 for a target absent from the workspace. Its `allowed_dependents`
   list is `sc-runtime-desktop` and `sc-runtime`. Its `allowed_dependencies` are `tokio`, `reqwest`,
   `serde`, `serde_json`, `sc-error` and `futures`.
4. `sc-lint lint sc-boundary --root crates/sc-transport` exits 0. Root
   `just lint` across all four manifests stays with a-5.
5. `cargo test -p sc-transport` passes from a clean checkout.

---

## NFR-TRN-0004: `sc-transport` returns `TransportError`, never panics

**Status:** Active  
**Version:** 1.2.0
**Last Updated:** 2026-12-27

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): `TransportError` is the one
enum `sc-transport` declares with `sc_error::error_codes!`, and a fallible
function may return `sc_error::Error` instead, as
[NFR-RUN-0009](../requirements.md) allows. A generated variant holds only
scalar values, so the underlying error is the `sc_error::Error` source.

Public functions return `TransportError` or `sc_error::Error` only
(statement below). `TransportCause` is the `Error::source` value. It is not a
function's `Err` type.

The rule is owned by [NFR-RUN-0009](../requirements.md), which applies to
every library crate of the workspace; this item applies it to
`sc-transport` and adds no exception. The sc-runtime design states the rule
for `sc-config` only; applying it to `sc-transport` is decided in this
document. A comment does not make a panicking use (statement below) acceptable.

No public function or method may panic because of caller input (for example
an unparseable endpoint string or a missing path) or because of environment
state (for example a missing directory, a refused connection or an
unreadable environment variable).

Every variant, its stable code, its cause payload, and its recovery are the
error-inventory table in [ADR-TRN-0001](architecture.md). The variants are
`InvalidName`, `InvalidEndpoint`, `MissingTcpPort`,
`InstanceRootUnavailable`, `DaemonNotRunning`, `ResponseDecode`, `TimedOut`,
`Request`, `Bind`, `EndpointBusy`, `NotASocket`, and `UnsupportedEndpoint`
(a UDS endpoint on a non-Unix target).

**MUST statements:**

- Every public function and method of the crate `sc-transport` that can fail MUST return `Result<T, TransportError>` or `Result<T, sc_error::Error>`, where `TransportError` is the one public `enum` that the `sc_error::error_codes!` invocation of this crate declares.

**MUST NOT statements:**

- Non-test code of `sc-transport` MUST NOT use any of the following where it is reachable from a public function: `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`, panicking `[]` indexing.
- Public signatures MUST NOT use opaque error types such as `anyhow::Error` or `Box<dyn std::error::Error>`.

### Rationale

The crate runs inside long-lived daemons and inside CLIs driven by agents. A
panic there is an outage, or a failure no caller can parse. A typed enum lets
callers branch on the variant, and lets a generated `main.rs` turn errors
into exit codes. The same rule applies to every library crate in the
workspace: public APIs return `Result<T, E>` with one typed error enum per
crate ([ADR-RUN-0006](../architecture.md)).

### Success Criteria

1. Inspection of the public API (`cargo doc -p sc-transport --all-features`)
   shows every fallible function returns `Result<_, TransportError>` or
   `Result<_, sc_error::Error>`, `TransportError` is declared by an
   `sc_error::error_codes!` invocation, and no
   signature mentions `anyhow` or `Box<dyn Error>`.
2. Inspection of non-test code in `crates/sc-transport/src` finds none of
   `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`,
   panicking `[]` indexing, reachable from a public function.
3. For each `TransportError` variant there is at least one test that
   triggers it and matches on that variant.
4. A test passes an unparseable endpoint value to the resolver and asserts
   `Err`; a test binds in a directory that does not exist and asserts `Err`.
