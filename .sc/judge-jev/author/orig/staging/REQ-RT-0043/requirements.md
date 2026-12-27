# Requirement: endpoint configuration is `TransportConfig` of `sc-transport`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0043: endpoint configuration is `TransportConfig` of `sc-transport`

**Status:** Active  

### Requirement Statement

`TransportConfig` holds the endpoint and instance-root portion of
configuration (`endpoint`, `instance_root`, `tcp_port`); its field list is the
one [REQ-TRN-0001](../../../sc-transport/requirements.md) froze. A project's
CLI, which cannot name `DaemonConfig` because it does not depend on
`sc-runtime`, uses `TransportConfig` directly.

**MUST statements:**

- `TransportConfig` MUST be a `serde::Deserialize` type exported by sc-transport with default features.
- `DaemonConfig` MUST embed `TransportConfig` as its `transport` field.

### Rationale

The daemon and the CLI read the same endpoint settings, so they share one
type from the crate both depend on. This record was divided from
[REQ-RT-0008](../REQ-RT-0008/requirements.md) version 1.1.0; the field split
of `DaemonConfig` is recorded in [REQ-RT-0001](../REQ-RT-0001/requirements.md).

### Success Criteria

**Acceptance Criteria:**

- [ ] A crate that depends on `sc-transport` with default features only, and not on `sc-runtime`, deserializes a `TransportConfig` value.
- [ ] Inspection of `sc-runtime`: the type of `DaemonConfig.transport` is `sc_transport::TransportConfig`.

### Related Documents

[REQ-TRN-0001](../../../sc-transport/requirements.md) `TransportConfig` field list.

### Dependencies

**Related:**

- [REQ-RT-0001](../REQ-RT-0001/requirements.md)
- [REQ-RT-0008](../REQ-RT-0008/requirements.md)
