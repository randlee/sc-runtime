# `sc-transport` Architecture

**ID Range:** ADR-TRN-0001 through ADR-TRN-0006  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23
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
| `Endpoint` (`Uds(PathBuf)` or `Tcp(SocketAddr)`) | default | `#[non_exhaustive]` resolved address; text form `uds:<path>` or `tcp:<socket-addr>`. `Endpoint::parse_os` accepts `OsStr` flag and environment values, including a non-UTF-8 UDS path on Unix |
| `AppName` | default | client wire identity for `resolve_endpoint` and `instance_root` |
| `resolve_endpoint`, `resolve_endpoint_from_env`, `instance_root` | default | the one resolver both sides call. `resolve_endpoint_from_env` is the ADR-TRN-0002 point 5 convenience and reads only `SC_ENDPOINT`. `instance_root_from_base` is crate-private so tests can pass a base without a second public resolver |
| `TransportConfig` | default | `#[non_exhaustive]` `serde::Deserialize` value a CLI config uses directly and `sc_runtime::DaemonConfig` embeds. Fields: `endpoint`, `instance_root`, `tcp_port` |
| `Client`, `Client::new(Endpoint)`, `get`, `post` | default | typed HTTP client over reqwest. v0.1 timeouts are fixed at two seconds. The extension point is a future `#[non_exhaustive] ClientOptions` and `Client::with_options`; v0.1 does not define that type |
| `TransportError`, `TransportCause`, `CODE_*` | default | typed errors. `CODE_*` are the stable codes. `TransportCause` is the `Error::source` chain, not a second `Result` error |
| `bind(&Endpoint)`, `Listener` | `server` | one listener type `axum::serve` accepts. The associated stream and address types are opaque, `#[doc(hidden)]`, and not facade items. Callers use `Listener::local_endpoint` and `axum::serve` |

---

- [ADR-TRN-0001](adr/ADR-TRN-0001.md): Client uses reqwest `unix_socket`, no custom connector
- [ADR-TRN-0002](adr/ADR-TRN-0002.md): One endpoint resolver shared by daemon and CLI
- [ADR-TRN-0003](adr/ADR-TRN-0003.md): Response types and `OpError` mapping belong to the caller
- [ADR-TRN-0004](adr/ADR-TRN-0004.md): The `server` cargo feature gates axum and listener binding
- [ADR-TRN-0005](adr/ADR-TRN-0005.md): Transport access control is UDS file permissions only
- [ADR-TRN-0006](adr/ADR-TRN-0006.md): endpoint lock guards UDS replacement and listener lifetime
