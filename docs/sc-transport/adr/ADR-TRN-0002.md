# Architecture Decision: One endpoint resolver shared by daemon and CLI

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23  
**Owner:** sc-runtime maintainers  

---

## ADR-TRN-0002: One endpoint resolver shared by daemon and CLI

**Status:** Active  
**Decision Date:** 2026-09-19  

### Context

A daemon and its CLI are separate binaries. The CLI must find the address
the daemon listens on with no coordination at run time: there is no
registry process to ask. The address can come from several places: a
`--endpoint` command-line flag, the `SC_ENDPOINT` environment variable, the
project's configuration, or a platform default. Tests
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
   configuration ([REQ-RUN-0310](../../requirements.md)). In a daemon,
   `sc_runtime`'s `run()` calls the instance-root function and the resolver
   and has no endpoint logic of its own; the daemon's `main.rs` puts the
   parsed `--endpoint` value, the configured endpoint and any explicit
   instance root into `DaemonConfig`, which carries them to `run()`
   ([REQ-RT-0008](../../sc-runtime/requirements.md)). No other code in the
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
   [REQ-RT-0001](../../sc-runtime/requirements.md).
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
([REQ-RUN-0301](../../requirements.md)). This crate does not close that point.

### Rationale

If each binary combined those sources with its own code, they could
disagree and never meet.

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
[REQ-TRN-0001](../requirements/REQ-TRN-0001.md); the end-to-end tests of
[REQ-RUN-0310](../../requirements.md) and
[REQ-RT-0008](../../sc-runtime/requirements.md), in which a client and a daemon
given the same inputs meet; and a text search, done by the `arch-qa` review
agent, of non-test Rust source under `crates/` and `template/`: the strings
`daemon.sock`, `SC_ENDPOINT` and `127.0.0.1` appear only inside
`crates/sc-transport`, and no literal TCP port number appears as a default
anywhere.

### Related Documents

Source: sc-runtime design, 2026-09-19

- [REQ-TRN-0001](../requirements/REQ-TRN-0001.md)
- [REQ-TRN-0002](../requirements/REQ-TRN-0002.md)
- [REQ-RT-0008](../../sc-runtime/requirements.md)
- [REQ-RUN-0310](../../requirements.md)
