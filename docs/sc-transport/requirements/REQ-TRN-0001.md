# Requirement: Endpoint resolution order in `sc-transport`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## REQ-TRN-0001: Endpoint resolution order in `sc-transport`

**Status:** Active  

### Requirement Statement

In the crate's public-surface sketch the two cases of the resolver's result
are `Endpoint::Uds(PathBuf)` and `Endpoint::Tcp(SocketAddr)`, produced by
`resolve_endpoint(...)`.

The source table below lists the sources in precedence order. This
precedence order is decided in this document; the sc-runtime design lists the
sources (`--endpoint`, `SC_ENDPOINT`, config, platform default) but not their
order.

| Order | Source | How the value reaches the resolver |
|---|---|---|
| 1 | the `--endpoint` command-line flag | The calling binary parses the flag (the crate MUST NOT depend on `clap` or parse `argv`) and passes the value, or "absent", as an argument. |
| 2 | the `SC_ENDPOINT` environment variable | The value of the process environment variable named exactly `SC_ENDPOINT`, passed to the resolver as an explicit argument (the value, or "absent"). |
| 3 | the endpoint from the caller's configuration | The caller passes it as an argument. The crate MUST NOT depend on `sc-config`. |
| 4 | the platform default | Computed by the crate, see below. |

The crate MAY also offer a convenience form of the resolver
that reads the variable itself. The explicit `SC_ENDPOINT` input and the
convenience form are decided in this document; the sc-runtime design names `SC_ENDPOINT` as a
source but does not say who reads it.

The platform-default table:

| Platform | Default endpoint |
|---|---|
| macOS and Linux | UDS at `<instance-root>/daemon.sock` |
| Windows | TCP on IP address `127.0.0.1`, with the port taken from the caller's configuration |

`<instance-root>` is the per-application, per-user directory resolved by
sc-transport, or an explicitly supplied path. On Unix the default base is
non-empty `XDG_RUNTIME_DIR`, otherwise `$HOME/.local/state`. On Windows it
is `LOCALAPPDATA`. The path is `<base>/<app>`
([REQ-TRN-0002](REQ-TRN-0002.md)). `instance_root` does not create it.

The Windows address `127.0.0.1` is stated by the sc-runtime design. That the
Windows port comes from the caller's configuration is decided in this
document: the design states "port from config" for cross-host TCP and names
no port for the Windows default.

That the endpoint and instance-root portion of a project's configuration is
one public `serde::Deserialize` type of this crate follows from two other
binding facts: the CLI and the daemon must give the resolver the same configuration
value, and a CLI MUST NOT depend on `sc-runtime`, so it cannot name
`sc_runtime::DaemonConfig`. `DaemonConfig` embeds that public type
([REQ-RT-0001](../../sc-runtime/requirements.md),
[REQ-RT-0008](../../sc-runtime/requirements.md)); a CLI's configuration uses it
directly. The resolver takes source 3 and the explicit instance root from a
value of that public type or from its fields.

Any code that needs the string form of a resolved endpoint, including
`sc_runtime::testing::DaemonFixture`
([REQ-RT-0006](../../sc-runtime/requirements.md)), obtains it from the
reverse conversion and does not format it itself. This follows from REQ-RT-0006 and
[REQ-RT-0008](../../sc-runtime/requirements.md), which bar `sc-runtime` from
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
  [REQ-RT-0001](../../sc-runtime/requirements.md); that type embeds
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
configuration stays with [REQ-RUN-0301](../../requirements.md). This crate does
not decide that.

**MUST statements:**

- The crate `sc-transport` (`crates/sc-transport`) MUST expose one public
  endpoint resolver that both a daemon binary and a CLI binary call to learn
  where the daemon listens.
- The resolver's result MUST be one of exactly two cases: a Unix domain
  socket (UDS) path, or a TCP socket address.
- The resolver MUST pick the first source in the source table that supplies
  a value.
- The resolver MUST accept the `SC_ENDPOINT` value as an explicit input, so
  that a caller or a test can supply it without changing the process
  environment.
- The convenience form of the resolver MUST read the `SC_ENDPOINT` variable
  with `std::env::var_os("SC_ENDPOINT")`.
- After reading the variable, the convenience form of the resolver MUST
  call the explicit-input form.
- The platform default MUST be the default endpoint that the
  platform-default table gives for the platform.
- The endpoint and instance-root portion of a project's configuration MUST
  be one public type exported by `sc-transport` with default features.
- The public type that holds the endpoint and instance-root portion of a
  project's configuration MUST implement `serde::Deserialize`.
- A source value that cannot be parsed as an endpoint MUST produce an `Err`
  of the crate's error enum `TransportError`.
- The crate MUST also provide, with default features, the reverse
  conversion: from a resolved endpoint to the string form accepted by
  `--endpoint` and `SC_ENDPOINT`.
- Parsing the string rendered by the reverse conversion MUST yield an
  endpoint equal to the original.

**MUST NOT statements:**

- The convenience form of the resolver MUST NOT use `std::env::var` or
  `std::env::vars`.
- The crate MUST NOT contain a literal TCP port number that it uses as a
  default; TCP ports come only from an override or from the caller's
  configuration ([ADR-TRN-0002](../adr/ADR-TRN-0002.md)).
- The resolver MUST NOT panic when a source value cannot be parsed as an
  endpoint.
- The resolver MUST NOT silently fall through to the next source when a
  source value cannot be parsed as an endpoint.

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
([REQ-RUN-0310](../../requirements.md)), and `sc-runtime`'s `run()`, which
resolves the daemon's bind endpoint only through this resolver
([REQ-RT-0008](../../sc-runtime/requirements.md)).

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
