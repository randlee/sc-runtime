# `sc-transport` Requirements

**ID Range:** REQ-TRN-0001 through REQ-TRN-0006; NFR-TRN-0001 through NFR-TRN-0004  
**Status:** Draft  
**Created:** 2026-09-19  
**Last Updated:** 2026-10-23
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
| REQ-TRN-0001 through REQ-TRN-0006 | Requirements | - |
| NFR-TRN-0001 through NFR-TRN-0004 | Non-functional requirements | - |

---

- [REQ-TRN-0001](requirements/REQ-TRN-0001.md): Endpoint resolution order in `sc-transport`
- [REQ-TRN-0002](requirements/REQ-TRN-0002.md): Instance root directory resolution in `sc-transport`
- [REQ-TRN-0003](requirements/REQ-TRN-0003.md): UDS and TCP listener binding behind the `server` feature
- [REQ-TRN-0004](requirements/REQ-TRN-0004.md): UDS socket file permissions and stale-file replacement
- [REQ-TRN-0005](requirements/REQ-TRN-0005.md): Typed HTTP client `Client` built on reqwest
- [REQ-TRN-0006](requirements/REQ-TRN-0006.md): Typed error `DaemonNotRunning` (`DAEMON.NOT_RUNNING`)
- [NFR-TRN-0001](requirements/NFR-TRN-0001.md): `sc-transport` links axum only behind `server`
- [NFR-TRN-0002](requirements/NFR-TRN-0002.md): No `hyperlocal`, custom connector or hand-written HTTP
- [NFR-TRN-0003](requirements/NFR-TRN-0003.md): `sc-transport` depends on no other workspace crate
- [NFR-TRN-0004](requirements/NFR-TRN-0004.md): `sc-transport` returns `TransportError`, never panics
