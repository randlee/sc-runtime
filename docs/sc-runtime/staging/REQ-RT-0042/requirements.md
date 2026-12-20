# Requirement: endpoint inputs reach `run` inside `DaemonConfig`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0042: endpoint inputs reach `run` inside `DaemonConfig`

**Status:** Active  

### Requirement Statement

The endpoint inputs are the `--endpoint` flag value, the configured endpoint
and the explicit instance root. `DaemonConfig.endpoint_flag` (`Option<String>`)
carries the flag. `transport` embeds `TransportConfig`, whose `endpoint` and
`instance_root` carry the other two
([REQ-RT-0043](../REQ-RT-0043/requirements.md)). The project's `main` parses
`--endpoint` and places the value in `DaemonConfig` before calling
`Daemon::builder`.

**MUST statements:**

- The endpoint inputs MUST reach `run` inside the `DaemonConfig` passed to `Daemon::builder`.

**MUST NOT statements:**

- `DaemonBuilder` MUST NOT gain a method that takes an endpoint input.
- sc-runtime MUST NOT parse the command line.

### Rationale

The builder keeps a fixed assembly order, so the endpoint inputs use a named
carrier, and `DaemonConfig` is the only value the project hands to `run()`. The builder takes only `app` and `&DaemonConfig`.
That `main` parses the command line is decided in this document; it follows
from the builder taking only `app` and `&DaemonConfig`. This record was
divided from [REQ-RT-0008](../REQ-RT-0008/requirements.md) version 1.1.0; the
field split of `DaemonConfig` is recorded in
[REQ-RT-0001](../REQ-RT-0001/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test starts a daemon whose `DaemonConfig` carries an explicit instance root and an endpoint override, with no other input, and a client resolving with the same inputs reaches it.
- [ ] Inspection of `crates/sc-runtime/src`: outside `#[cfg(test)]` code, there is no use of `std::env::args` or `std::env::args_os`, and no public method of `DaemonBuilder` takes an endpoint input.

### Dependencies

**Related:**

- [REQ-RT-0008](../REQ-RT-0008/requirements.md)
- [REQ-RT-0001](../REQ-RT-0001/requirements.md) `DaemonConfig` field split.
- [REQ-RT-0043](../REQ-RT-0043/requirements.md) `TransportConfig`.
