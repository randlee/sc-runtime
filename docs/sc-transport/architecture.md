# `sc-transport` Architecture

**ID Range:** ADR-TRN-0001 through ADR-TRN-0006  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-20
**Owner:** sc-runtime maintainers  

---

Crate-level architecture and ADRs for `sc-transport`. Repo-level architecture is in
[`../architecture.md`](../architecture.md); this crate's requirements are in
[`requirements.md`](requirements.md); its boundary manifest is
`boundaries/sc-transport/`. ADRs follow
the shared SC requirement and ADR templates. Every ADR here is Active
and binding; an ADR changes only through a later ADR that names it.

## Role

A leaf crate with two halves. Endpoint resolution and the client are always
built; listener binding is behind the `server` feature. The crate moves HTTP
over a socket and reports transport facts. It knows nothing about envelopes,
operations or stores.

## Public surface

| Item | Feature | Purpose |
|---|---|---|
| `Endpoint` (`Uds(PathBuf)` or `Tcp(SocketAddr)`) | default | `#[non_exhaustive]` resolved address; text form `uds:<path>` or `tcp:<socket-addr>`. `resolve_endpoint` accepts `OsStr` flag and environment values, including a non-UTF-8 UDS path on Unix |
| `AppName`, `TryFrom<&str>`, `TryFrom<String>` | default | client wire identity for `resolve_endpoint` and `instance_root`; `try_from` validates as `AppName::new` ([REQ-TRN-0012](requirements.md)) |
| `resolve_endpoint`, `resolve_endpoint_from_env`, `instance_root` | default | the one resolver both sides call. `resolve_endpoint_from_env` is the ADR-TRN-0002 point 5 convenience and reads only `SC_ENDPOINT`. `instance_root_from_base` is crate-private so tests can pass a base without a second public resolver |
| `TransportConfig` | default | `#[non_exhaustive]` `serde::Deserialize` value a CLI config uses directly and `sc_runtime::DaemonConfig` embeds. Fields: `endpoint`, `instance_root`, `tcp_port` |
| `Client`, `Client::new(Endpoint)`, `Client::with_request_timeout(Duration)`, `get`, `post` | default | typed HTTP client over reqwest. Connect and request timeouts default to two seconds; `with_request_timeout` replaces the request timeout (REQ-TRN-0007) |
| `Client::with_header` | default | default header sent on every later request; invalid name or value is `TransportError::Request` ([REQ-TRN-0013](requirements.md)) |
| `Client::new_with_test_timeouts`, `Client::get_with_test_expiry` | `test-hooks` | test-only: caller-chosen connect and request timeouts ([REQ-TRN-0014](requirements.md)); a GET ended by a test-supplied expiry future ([REQ-TRN-0016](requirements.md)). `sc-runtime`'s `test-util` feature enables `test-hooks` |
| `HANDLER_TIMEOUT` | default | `Duration` of 30 seconds: the deadline the daemon gives a handler. The daemon's router sets its handler deadline from it, and a client sets its request timeout from it (REQ-TRN-0007) |
| `TransportError`, `TransportCause`, `CODE_*` | default | typed errors. `CODE_*` are the stable codes. `TransportCause` is the `Error::source` chain, not a second `Result` error |
| `bind(&Endpoint)`, `Listener` | `server` | one listener type `axum::serve` accepts. The associated stream and address types, `ListenerStream` and `ListenerAddr`, are opaque, `#[doc(hidden)]`, not re-exported from the crate root, and not facade items ([REQ-TRN-0015](requirements.md)). Callers use `Listener::local_endpoint` and `axum::serve` |

---

## ADR-TRN-0001: Client uses reqwest `unix_socket`, no custom connector

**Status:** Active  
**Version:** 2.1.0  
**Last Updated:** 2026-12-27  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19  

### Context

The client half of the crate `sc-transport` (`crates/sc-transport`) sends
HTTP requests from a CLI to a local daemon. On macOS and Linux the default
transport is a Unix domain socket (UDS); on Windows and for cross-host use
it is TCP. Most Rust HTTP clients historically spoke only TCP, so an early
draft of this project assumed HTTP over a Unix socket needed the
`hyperlocal` crate or a hand-written hyper connector. That is no longer
true: reqwest 0.13 provides `ClientBuilder::unix_socket(path)`. The project
prefers standard crates used the documented way over code it must own.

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

`Client::new(Endpoint)` stays the handoff constructor. Its connect and
request timeouts are each two seconds.
`Client::with_request_timeout(self, Duration) -> Self` replaces the request
timeout. `Client::with_header(self, &'static str, &str) -> Result<Client, TransportError>`
sets a default header that every later request carries; it is the way default
headers are set (REQ-TRN-0013). `sc_transport::HANDLER_TIMEOUT` (30 seconds) is the deadline the
daemon gives a handler, and a client sets its request timeout from it
(REQ-TRN-0007). Outside tests the connect timeout stays two seconds; the
`test-hooks` constructor `Client::new_with_test_timeouts` sets both timeouts
for tests (REQ-TRN-0014).

2026-12-20 (2.0.0): the request timeout moved from `ClientOptions` to
`Client::with_request_timeout`, and `HANDLER_TIMEOUT` is published (owner
ruling, decision run-phase-j.245). `Client::with_header` is recorded as the
way default headers are set, and `ClientOptions` is dropped (ruling
run-phase-j.246.11).

### Rationale

reqwest 0.13 already sends HTTP over a Unix socket, so a connector of our
own would be code to write, test and maintain with no gain. The project
prefers standard crates used the documented way. The handler deadline and
the client request timeout cross the daemon/client boundary, so they are a
published, typed constant and a public setter rather than private
two-second values a caller must fork the client to change.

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

Error inventory:

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `TransportError`
is the enum declared with `sc_error::error_codes!`, one row per variant below;
a variant holds plain values only. Where the table lists `cause`, the
underlying error is the `sc_error::Error` source (a `TransportCause`), not a
variant field.

Every `TransportError` variant is a `Result` value. `code()` returns the
stable code (the row's `wire` code); no variant has a `code` field.
`TransportCause` is not a second `Result` error. The remediation is the
code's hint.

| Variant | Failure | Stable code | Payload | Recovery |
|---|---|---|---|---|
| `InvalidName` | `AppName::new` rejected the string | `APP.INVALID_NAME` | `name`, `detail` | `detail` says empty, longer than 64 bytes, or which character was outside ASCII `A-Z`, `a-z`, `0-9`, `-`, `_` |
| `InvalidEndpoint` | Endpoint text did not parse | `TRANSPORT.INVALID_ENDPOINT` | `detail`; the parse error is the source | Use `uds:<path>` or `tcp:<socket-addr>`. An empty string is invalid |
| `MissingTcpPort` | Windows default has no `tcp_port` | `TRANSPORT.MISSING_TCP_PORT` | `detail` | `detail` says to set `TransportConfig.tcp_port` or pass a `tcp:` override. This crate has no default port |
| `InstanceRootUnavailable` | Per-user base directory is missing | `TRANSPORT.INSTANCE_ROOT_UNAVAILABLE` | `detail` | Set `XDG_RUNTIME_DIR` or `HOME` on Unix, or `LOCALAPPDATA` on Windows, or pass `TransportConfig.instance_root` |
| `DaemonNotRunning` | UDS path missing, or the connection was refused | `DAEMON.NOT_RUNNING` | `endpoint`, `cause` | Report the code, endpoint, and cause. The cause is the `sc_error::Error` source, and the remediation is the code's hint. The variant has no `AppName`. This crate does not name `daemon start` |
| `ResponseDecode` | The body is not `T` | `TRANSPORT.RESPONSE_DECODE` | `status`, `cause`, `body_preview` | `body_preview` is a lossy UTF-8 prefix of at most 512 bytes. Read `status`, `cause`, and that preview. A body that is `T` is `Ok(T)` at every HTTP status |
| `TimedOut` | The connect timeout (two seconds) or the request timeout (two seconds unless set by `with_request_timeout`) elapsed | `TRANSPORT.TIMED_OUT` | `endpoint`, `cause` | Raise the request timeout with `with_request_timeout`, for example to `HANDLER_TIMEOUT`. Outside `test-hooks` the connect timeout is fixed (REQ-TRN-0014). This is neither `DaemonNotRunning` nor `ResponseDecode` |
| `Request` | Other client failure, including a directory path and a UDS endpoint on non-Unix | `TRANSPORT.REQUEST` | `endpoint`, `cause` | Correct the endpoint. This is not a down-daemon signal |
| `Bind` | The listener could not bind | `TRANSPORT.BIND` | `endpoint`, `cause` | Free the address or create the parent directory. This crate does not create it |
| `UnsupportedEndpoint` | UDS was requested on non-Unix | `TRANSPORT.UNSUPPORTED_ENDPOINT` | `endpoint`, `cause` | Use a `tcp:` endpoint. Unix domain sockets are not available on this platform |
| `EndpointBusy` | Another listener holds the endpoint lock | `TRANSPORT.ENDPOINT_BUSY` | `endpoint`, `cause` | Leave the live socket in place |
| `NotASocket` | The UDS path exists and is not a socket | `TRANSPORT.NOT_A_SOCKET` | `endpoint`, `cause` | The path is left unchanged |

Enforced by: inspection of `crates/sc-transport/Cargo.toml` (no
`hyperlocal`; `reqwest` at `0.13` with `json` and without `rustls`);
`cargo tree -p sc-transport -e normal --prefix none`, with and without
`--features server`, printing no line beginning with `hyperlocal ` or
`rustls ` (the name followed by a space). The same check is the
`dependencies` integration test. The `arch-qa` review agent checks the
source for a custom connector or hand-written HTTP.

### Related Documents

- [REQ-TRN-0005](requirements.md)
- [NFR-TRN-0002](requirements.md)

---

## ADR-TRN-0002: One endpoint resolver shared by daemon and CLI

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19  

### Context

A daemon and its CLI are separate binaries. The CLI must find the address
the daemon listens on with no coordination at run time: there is no
registry process to ask. The address can come from several places: a
`--endpoint` command-line flag, the `SC_ENDPOINT` environment variable, the
project's configuration, or a platform default. If each binary combined
those sources with its own code, they could disagree and never meet. Tests
and multi-instance setups also need to move both binaries to another
address with one setting.

### Decision

The crate `sc-transport` exposes `resolve_endpoint(&AppName, flag: Option<&OsStr>, environment: Option<&OsStr>, &TransportConfig)`. The daemon binary and the CLI binary both call it, or they call `resolve_endpoint_from_env`, which reads only `std::env::var_os("SC_ENDPOINT")` and then calls `resolve_endpoint`. It returns a UDS path or a TCP socket address, taken from the first of these sources that supplies a value:

1. the `--endpoint` flag value, parsed by the calling binary and passed in;
2. the value of the `SC_ENDPOINT` environment variable, passed in as an
   explicit input;
3. the endpoint from the caller's configuration, passed in;
4. the platform default: UDS at `<instance-root>/daemon.sock` on macOS and
   Linux; TCP on `127.0.0.1` with the port from configuration on Windows.

`<instance-root>` is the per-application, per-user directory from
`instance_root(&AppName)`, or `TransportConfig.instance_root` used
unchanged. On Unix the default base is non-empty `XDG_RUNTIME_DIR`,
otherwise `$HOME/.local/state`. On Windows the base is `LOCALAPPDATA`. The
path is `<base>/<app>`. `instance_root` does not create the directory.

Further decision points:

5. The resolver accepts the `SC_ENDPOINT` value as an explicit input. A
   convenience form may read the variable itself, only with
   `std::env::var_os("SC_ENDPOINT")`, and then calls the explicit form.
   Decided in this document.
6. Who calls the resolver. In a CLI, the `cli` crate's own code calls it
   with the parsed `--endpoint` value, the `SC_ENDPOINT` value and its
   configuration ([REQ-RUN-0310](../requirements.md)). In a daemon,
   `sc_runtime`'s `run()` calls the instance-root function and the resolver
   and has no endpoint logic of its own; the daemon's `main.rs` puts the
   parsed `--endpoint` value, the configured endpoint and any explicit
   instance root into `DaemonConfig`, which carries them to `run()`
   ([REQ-RT-0008](../sc-runtime/requirements.md)). No other code in the
   daemon, the CLI or `sc-runtime` computes an endpoint.
7. The endpoint and instance-root portion of configuration is one public
   `serde::Deserialize` type exported by `sc-transport` with default
   features. A CLI cannot name `sc_runtime::DaemonConfig` because a CLI does
   not depend on `sc-runtime`, so the shared type lives here. The type is
   `TransportConfig`. It is `#[non_exhaustive]`. Its fields are
   `endpoint: Option<String>`, `instance_root: Option<PathBuf>`, and
   `tcp_port: Option<u16>`. It has no `additional_endpoints` field.
   v0.1 binds exactly one listener for one config. A later dual-bind adds a
   field on this type. v0.1 does not ignore a reserved value. a-5 embeds
   this type and does not decide a second shape. `DaemonConfig` embeds
   `TransportConfig`; the surrounding `DaemonConfig` field names stay with
   [REQ-RT-0001](../sc-runtime/requirements.md).
8. TCP ports come from project configuration (or from an explicit
   override). Port ranges are allocated per project in the central port
   registry kept in the synaptic-canvas repository. No TCP port is
   hard-coded in the crates of this workspace or in the template.
9. On Windows, a platform default with no `tcp_port` is
   `TransportError::MissingTcpPort`. An override that names `uds:<path>`
   still resolves to a UDS endpoint. Use of that endpoint on Windows fails
   in `Client::new` or `bind`.
10. v0.1 of this crate binds exactly one listener per `TransportConfig`.
    `bind` may still be called twice by a caller that already has two
    endpoints. The transport dual-bind question is closed.
    `sc_runtime::Daemon::builder()` remains owned by sc-runtime. a-5 copies
    this decision into the root documents.

The order of sources 1 to 3 is decided in this document; the sc-runtime
design names the sources but not their precedence. The Windows address
`127.0.0.1` is stated by the design; that the Windows port comes from
configuration is decided in this document.

OPEN: Whether v0.1 of the template renders a default TCP port into a
generated project's configuration is not decided
([REQ-RUN-0301](../requirements.md)). This crate does not close that point.

### Consequences

Agreement between daemon and CLI is structural, not a convention to
remember. An override works identically on both sides, which tests and
multi-instance setups rely on. The crate does not parse command lines or
load configuration, so it needs neither `clap` nor `sc-config`; the calling
binary passes those values in. A user who sets `SC_ENDPOINT` for the CLI but
not for the daemon will still get a mismatch; the resolver cannot prevent
different inputs.

### Alternatives Considered

- Discovery files: the daemon writes its address to a file that the CLI
  reads. Rejected because it adds state that goes stale after a crash, and
  the file's own location would still need a shared resolver.
- Port scanning: the CLI probes a port range for the daemon. Rejected
  because it is slow, unreliable, and does not apply to UDS.
- Separate client and server defaults: each binary holds its own default
  logic. Rejected because the two copies can drift apart, which is the exact
  failure this decision removes.

### Implementation

Enforced by: the precedence unit tests of
[REQ-TRN-0001](requirements.md); the end-to-end tests of
[REQ-RUN-0310](../requirements.md) and
[REQ-RT-0008](../sc-runtime/requirements.md), in which a client and a daemon
given the same inputs meet; and a text search, done by the `arch-qa` review
agent, of non-test Rust source under `crates/` and `template/`: the strings
`daemon.sock`, `SC_ENDPOINT` and `127.0.0.1` appear only inside
`crates/sc-transport`, and no literal TCP port number appears as a default
anywhere.

### Related Documents

- [REQ-TRN-0001](requirements.md)
- [REQ-TRN-0002](requirements.md)
- [REQ-RT-0008](../sc-runtime/requirements.md)
- [REQ-RUN-0310](../requirements.md)

---

## ADR-TRN-0003: Response types belong to the caller; transport errors pass on as `sc_error::Error`

**Status:** Active  
**Version:** 2.0.0  
**Last Updated:** 2026-12-27  
**Decision Date:** 2026-09-19  
Amended: 2026-12-27 (owner, phase-m, ANC-002, ANC-003). `TransportError` is
the enum of `sc-transport`'s `sc_error::error_codes!` invocation; its errors
cross crates as `sc_error::Error` through `?`. The `sc-command` constructor
that mapped the code into an `OpError` is removed, with `OpError` and
`suggested_action`; remediation is the code's hint.  
Amended: 2026-10-23 by sprint a-3. `DaemonNotRunning` carries `code`,
the endpoint, and the cause. Sprint a-1 (2026-10-24,
[ADR-RUN-0004](../architecture.md)) kept the code a `&'static str`.
Source: decided in this document; applies repo [ADR-RUN-0003](../architecture.md)  

### Context

Two facts pull `sc-transport` toward knowing the types of the crate
`sc-command`. First, the CLI example in the sc-runtime design receives an
`Envelope<Widget>` from `client.post(...)`, and `Envelope<T>` is defined in
`sc-command`. Second, the CLI must report `DAEMON.NOT_RUNNING` in the
sc-error/1 document that the envelope carries (ANC-003), and the owner
decided that errors cross crate boundaries as `sc_error::Error` through `?`,
with no conversion code between crates (ANC-002). But the repository rule is that `sc-config`, `sc-transport`
and `sc-command` are standalone crates with no dependency edges among them,
so each can be published and used alone
([ADR-RUN-0003](../architecture.md)). A dependency from `sc-transport` on
`sc-command` would break that rule.

### Decision

1. The `sc-transport` client methods `get` and `post` are generic over the
   response type `T: serde::de::DeserializeOwned`. The caller names the
   type, for example `Envelope<Widget>`. `sc-transport` never names
   `Envelope` or any other `sc-command` type.
2. `TransportError::DaemonNotRunning` is a variant of `TransportError`, the
   enum that `sc-transport`'s `sc_error::error_codes!` invocation declares,
   with the wire code `DAEMON.NOT_RUNNING`. It carries the endpoint; the cause
   is the source of the `sc_error::Error`; its remediation is the hint declared with the code. It carries no
   `AppName`, no `sc_observability_types::ErrorCode`, and no `Remediation`.
   This crate does not name `daemon start`. The error-inventory table under
   ADR-TRN-0001 lists every variant.
3. A `TransportError` reaches the generated `cli` crate as `sc_error::Error`
   through `?`. Neither `sc-command` nor the `cli` crate contains conversion
   code for `TransportError`; the failure envelope carries the error's
   sc-error/1 document ([REQ-CMD-0002](../sc-command/requirements.md)).
4. `crates/sc-transport/Cargo.toml` lists `sc-error` directly and does not list `sc-command`,
   `sc-observability`, `sc-observability-types`, or `sc-observability-otlp`.

The method and type names above are the pinned public contract. This
decision was made in this document; the sc-runtime design does not state
where the mapping lives.

### Rationale

- A generic `T` keeps `sc-transport` free of a dependency on `sc-command`, so the standalone crates stay independent ([ADR-RUN-0003](../architecture.md)).
- Declaring `DAEMON.NOT_RUNNING` in `sc-transport`'s own `sc_error::error_codes!` invocation and passing the error on as `sc_error::Error` through `?` removes the conversion code between crates, as the owner decided (ANC-002).

### Consequences

There is no dependency edge among the standalone crates, and `sc-transport`
is usable by a daemon and CLI pair that does not use the sc-ai-cli envelope
at all. Positive (2026-12-27): no crate holds conversion code for a
transport error, and `DAEMON.NOT_RUNNING` and its hint are declared once, in
`sc-transport`. Negative (2026-12-27): `sc-transport` depends on `sc-error`,
whose releases sc-runtime does not control; a caller that matched the
former `code` field of `DaemonNotRunning` must read the error's code
instead; and the hint, written in `sc-transport`, cannot name the
application's own CLI command.

### Alternatives Considered

- Keep a published `sc-command` constructor that maps the code, endpoint
  and cause into the envelope's error (the pre-2026-12-27 decision).
  Rejected because it is conversion code between crates, which the owner
  removed (ANC-002).
- `sc-transport` depends on `sc-command` and returns its error type directly.
  Rejected because it adds an edge between two crates that must stay
  standalone, and forces every user of the transport to take the envelope.
- A shared types crate that both depend on. Rejected because it is a fifth
  crate to publish and version for the sake of two strings.

### Implementation

Enforced by: `cargo tree -p sc-transport -e normal --prefix none`, with
and without `--features server`, printing no line beginning with
`sc-config `, `sc-command `, `sc-runtime `, `sc-runtime-db-sqlite `,
`sc-cron `, `sc-observability `, `sc-observability-types `, or
`sc-observability-otlp `
([NFR-TRN-0003](requirements.md)). The `dependencies` integration test runs
that check. The boundary manifest's `forbidden_edges` records the
workspace-member edges [REQ-RUN-0005](../requirements.md) requires, including
`sc-transport -> sc-runtime-db-sqlite`. sc-lint 0.8.0 exits 3 when a forbidden
target is absent from the workspace, so crates.io names and `sc-cron` (until
it is a member) stay off that list. The cargo-tree test is the gate for those
names. `axum` is allowed only with the
`server` feature. The manifest omits it because sc-lint 0.8.0 has no
feature key. `sc-lint lint sc-boundary --root crates/sc-transport` exits 0.
That the source never names `Envelope` or another `sc-command` type is checked by the
inspection criterion of [REQ-TRN-0005](requirements.md).

### Related Documents

- [REQ-TRN-0005](requirements.md)
- [REQ-TRN-0006](requirements.md)
- [NFR-TRN-0003](requirements.md)

---

## ADR-TRN-0004: The `server` cargo feature gates axum and listener binding

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19; applies repo [ADR-RUN-0003](../architecture.md)  

### Context

The crate `sc-transport` has two halves with different users. Listener
binding exists to feed `axum::serve` in a daemon, so it needs axum. Endpoint
resolution and the HTTP client are used by a CLI, and a CLI binary must link
none of axum, rmcp or sqlx: they would multiply its build time and binary
size. Both halves must agree on endpoints, so they belong in one crate. The
repository rule is that server-side code in the standalone crates sits
behind a `server` cargo feature that is off by default
([ADR-RUN-0003](../architecture.md)).

### Decision

In `crates/sc-transport`, `bind(&Endpoint) -> Result<Listener, TransportError>`
and `Listener` are compiled only under `#[cfg(feature = "server")]`. In
`Cargo.toml` the feature `server` is not in `default`, and `axum` is
`optional = true`, enabled only by `server`. Endpoint resolution, the client
and `TransportError` are in the default build. Within this workspace only
the crate `sc-runtime` enables `sc-transport/server`; a generated `cli` crate
depends on `sc-transport` with default features. `Listener` is one type.
`local_endpoint` reports the bound address, including a TCP port assigned
for port `0`. The `axum::serve::Listener` associated stream and address are
opaque structs with private inners. They are `#[doc(hidden)]` and are not
facade items, because route code must not branch on the transport. Callers
use `Listener::local_endpoint` and `axum::serve`.

`crates/sc-transport/Cargo.toml` is a temporary single-crate workspace
(`[workspace] members = ["."]` plus `[workspace.package]`, with
`Cargo.lock` beside it) so this leaf can build and run
`sc-lint lint sc-boundary --root crates/sc-transport` before a-5 registers
the crate. a-5 deletes that `[workspace]` table, `[workspace.package]`, and
`Cargo.lock` when it adds the member. A package cannot belong to two
workspaces. Do not copy the leaf workspace into a generated consumer.

### Consequences

A CLI that depends on `sc-transport` links tokio and reqwest but not axum.
CI must build and test the crate twice, with and without `server`, because
code behind a feature is otherwise not compiled. Cargo unifies features
across one build, so a workspace build that includes `sc-runtime` will
compile `sc-transport` with `server`, and a CLI built in that same build is
linked against the `server`-enabled crate. The property "a CLI links no
axum" is therefore defined for a CLI built as its own selection
(`cargo build -p cli`), and evidence must come from `cargo tree` on the CLI
or on this crate alone, not from a workspace build.

OPEN: Whether workspace-wide builds are exempt from the no-axum
property, or the crate must instead be split into a client crate and a
server crate, is not decided; the spike must measure it. The open point is
owned by [NFR-RUN-0001](../requirements.md) and
[ADR-RUN-0003](../architecture.md).

### Alternatives Considered

- Separate client and server crates (for example `sc-transport-client` and
  `sc-transport-server`). Not chosen because it doubles the crates to
  publish and version, and splits the shared endpoint resolver across crates
  or forces a third one. It is not equivalent to the feature: a crate split
  keeps axum out of a CLI even in a workspace-wide build, which the feature
  does not. It is reconsidered if the OPEN above is resolved against the
  feature.

### Implementation

Enforced by: `cargo tree -p sc-transport -e normal --prefix none`
printing no line beginning with `axum ` (the name followed by a space), and
the same command with `--features server` printing one; `just test` running
`cargo test -p sc-transport` and `cargo test -p sc-transport --features
server` ([REQ-RUN-0004](../requirements.md)). The boundary manifest format
has no cargo-feature key, so `sc-lint-boundary` does not enforce this
decision; it enforces only the inter-crate edges of
[NFR-TRN-0003](requirements.md).

### Related Documents

- [NFR-TRN-0001](requirements.md)
- [REQ-TRN-0003](requirements.md)

---

## ADR-TRN-0005: Transport access control is UDS file permissions only

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: sc-runtime design, 2026-09-19  

### Context

A daemon built on `sc-transport` serves every operation of an application
over HTTP, so anything that can open a connection to its listener can run
those operations. On macOS and Linux the default listener is a Unix domain
socket (UDS) file at `<instance-root>/daemon.sock`; on Windows, for
cross-host use and for browser frontends it is TCP. `<instance-root>` is the
per-application, per-user directory resolved by sc-transport, or an
explicitly supplied path. On Unix the default base is non-empty
`XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows the base is
`LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](requirements.md)). A UDS file can be protected by ordinary
file permissions, the approach dockerd uses. A TCP port has no such
protection: any local process, and for a non-loopback address any host that
can route to it, can connect. The sc-runtime design raises bearer tokens for
TCP listeners, and `Origin` and `Host` header checks on the `/mcp` route, as
ideas only and leaves them out of the build plan. Without a recorded
decision a reader cannot tell whether a TCP listener is meant to be
protected.

### Decision

1. On a UDS listener the only access control is the permission bits of the
   socket file. After `sc-transport` binds it, the file has no access for
   group and no access for others (`mode & 0o077 == 0`,
   [REQ-TRN-0004](requirements.md)). There is no token, no peer-credential
   check and no header check.
2. A TCP listener bound by `sc-transport` is unauthenticated in v0.1. Any
   process that can reach the address can call the daemon.
3. The only TCP address `sc-transport` computes by default is the loopback
   address `127.0.0.1` (the Windows platform default). Any other TCP address
   is used only when an override (`--endpoint`, `SC_ENDPOINT`) or the
   caller's configuration names it.
4. Bearer tokens for TCP listeners, and `Origin` and `Host` checks on
   `/mcp`, are deferred. v0.1 of `sc-transport` and `sc-runtime` contains no
   such check. Adding one needs a later ADR that names this one.
   Superseded by [ADR-RT-0006](../sc-runtime/staging/ADR-RT-0006/architecture.md) for the `Host` check only.
5. The socket file mode is `0o600`. The mode is set on the socket file only.
   The instance-root directory is left unchanged.

### Consequences

The default transport on macOS and Linux needs no port, no token and no
secret storage, and is private to the operating-system user. On Windows, and
wherever a project configures TCP, every local process of every user can
call the daemon; a project that configures a non-loopback address exposes
the daemon to the network with no authentication, and that is the
project's own decision and risk. A browser page can send requests to a
loopback TCP listener, because no `Origin` or `Host` check exists. These
limits are accepted for v0.1.

### Alternatives Considered

- A bearer token on TCP listeners: the daemon writes a secret to a
  user-only file and the client sends it in a header. Deferred because it
  needs token creation, storage and rotation code on both sides, and the
  default transport does not need it.
- `Origin` and `Host` header checks on `/mcp`: reject requests that come
  from a browser page or a rebound DNS name. Deferred for the same reason;
  it matters only when a daemon listens on TCP.
- UDS peer-credential checks (`SO_PEERCRED` and similar): the daemon asks
  the kernel for the connecting user id. Rejected because file permissions
  already restrict who can connect, and the call differs per platform.
- No TCP support until authentication exists. Rejected because Windows has
  no UDS client in reqwest, so Windows would have no transport at all.

### Implementation

Enforced by: the permission test of [REQ-TRN-0004](requirements.md)
(criterion 1: `mode & 0o077 == 0` after bind); the Windows default test of
[REQ-TRN-0001](requirements.md) (criterion 5: the address is `127.0.0.1`);
the `arch-qa` review agent checks that `crates/sc-transport/src` and
`crates/sc-runtime/src` contain no token, `Origin` or `Host` check and no
default TCP address other than `127.0.0.1`.

### Related Documents

- [REQ-TRN-0004](requirements.md)
- [REQ-TRN-0001](requirements.md)
- [REQ-TRN-0003](requirements.md)

---

## ADR-TRN-0006: endpoint lock guards UDS replacement and listener lifetime

**Status:** Active  
**Version:** 1.0.0  
**Decision Date:** 2026-09-19  
Source: decided in this document; the sc-runtime design does not state it  

### Context

A Unix domain socket (UDS) listener is a file. When a daemon process dies
without cleaning up (a crash, `kill -9`, power loss) the file stays, and the
next attempt to bind the same path fails with "address in use". A daemon
that cannot restart after a crash without manual cleanup is not acceptable.
But a socket file that exists may also belong to a daemon that is alive, and
removing it cuts that daemon off from every new client. The listener-binding
function of `sc-transport` (`bind(&Endpoint)`, behind the `server` cargo
feature) cannot tell the two cases apart reliably with a connect probe. The runtime's `<instance-root>/daemon.lock` is not sufficient:
two daemons may use different instance roots while an endpoint override makes
them target the same UDS path. Ownership must therefore be scoped to the
endpoint itself and must also protect standalone users of `sc-transport`.

### Decision

1. For a UDS endpoint `S`, `bind` first opens `S.lock` and attempts a
   nonblocking OS-exclusive lock. It performs no inspection or removal of
   `S` unless that lock succeeds. `S.lock` means the literal `.lock` suffix is
   appended to the complete socket path.
2. The returned `Listener` retains the endpoint lock for its lifetime. A
   competing bind that cannot acquire it returns a typed bind error and does
   not unlink, replace, chmod, or clean up `S`.
3. Once the lock is held, `bind` removes an existing stale socket file and
   binds a new socket at `S`. It does not use a connect probe or process
   check. Cleanup removes `S` only while the same listener holds `S.lock`.
   The `S.lock` file is never deleted; only the OS lock is released, avoiding
   an inode-replacement race between old and new contenders.
4. The endpoint lock complements rather than replaces
   `<instance-root>/daemon.lock`: runtime holds its instance lock before
   stores open, then `bind` acquires endpoint ownership immediately before
   touching the selected UDS path.
5. The bind rustdoc states the lock path, retention, replacement, failure,
   and cleanup behavior.
6. This decision is made in this document; the sc-runtime design states
   only that file permissions restrict access to the socket.
7. When the existing path is not a socket, `bind` returns
   `TransportError::NotASocket` and leaves the path in place.

### Consequences

A daemon restarts cleanly after a crash with no manual step, and endpoint
overrides cannot let a second instance unlink a live listener. The server
feature gains one small locking dependency and `Listener` retains one guard.
The lock, unlink of a stale socket, and permission change run inside
`tokio::task::spawn_blocking` during `bind`, so the async caller does not
stall a runtime worker. Drop of the listener still unlinks the socket
synchronously: `Drop` cannot await, and the unlink must happen while this
listener still holds the lock. Accept errors are retried using axum's handling;
errors other than connection failures use backoff while the listener stays bound.

### Alternatives Considered

- Connect probe: try to connect to the existing socket and unlink only if
  the connection is refused. Rejected because there is a race between the
  probe and the unlink, a live but overloaded daemon can look dead, and it
  duplicates a guarantee the singleton lock already gives.
- Fail with "address in use" and leave cleanup to the caller or the user.
  Rejected because every restart after a crash would then need a manual
  step or the same unlink code copied into every caller.
- Rely only on `sc-runtime`'s instance lock. Rejected because an endpoint
  override may point two independently locked instance roots at the same
  socket.

### Implementation

Enforced by: the stale-socket, competing-owner, rustdoc, cleanup, and
no-probe criteria of [REQ-TRN-0004](requirements.md); on the caller side, the
start-up order of `sc_runtime`'s `run()`, which takes `daemon.lock` before
`bind` acquires endpoint ownership
([REQ-RT-0001](../sc-runtime/requirements.md)).

### Related Documents

- [REQ-TRN-0004](requirements.md)
- [REQ-TRN-0003](requirements.md)
- [ADR-TRN-0005](architecture.md)
