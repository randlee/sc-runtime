# Requirement: `sc-runtime` does not load configuration

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## NFR-RT-0006: `sc-runtime` does not load configuration

**Status:** Active  

### Requirement Statement

Split from [NFR-RT-0002](../NFR-RT-0002/requirements.md). sc-runtime
receives a `&DaemonConfig` that the project has already loaded. Honouring the
`SC_ENDPOINT` endpoint override by way of the `sc-transport` endpoint
resolver is not loading configuration and is required
([REQ-RT-0008](../REQ-RT-0008/requirements.md)).
The same rules applied to `run` alone are owned by
[REQ-RT-0018](../REQ-RT-0018/requirements.md); this record owns them for the
whole crate.

**MUST NOT statements:**

- sc-runtime MUST NOT read a configuration file.
- sc-runtime MUST NOT call `sc_config::load`.
- sc-runtime MUST NOT read any environment variable other than `SC_ENDPOINT`.

### Rationale

Keeping config loading in `main.rs` lets the project report a config error
before anything else starts.

### Success Criteria

1. A search of `crates/sc-runtime/src` (excluding `#[cfg(test)]` code) finds
   no call to `sc_config::load`, no read of a config file, and no read of
   `SC_ENDPOINT`. `run` calls `sc_transport::resolve_endpoint_from_env`, which
   reads that variable.
2. A search of `crates/sc-runtime/src` (excluding `#[cfg(test)]` code) finds
   no `std::env::var`, `std::env::var_os` or `std::env::vars` call.

---
