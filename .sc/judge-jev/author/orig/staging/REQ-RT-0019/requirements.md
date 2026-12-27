## REQ-RT-0019: No extension points in start-up

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

`.logger(...)` only replaces the event handle carried by the builder and does not add or reorder a start-up step ([REQ-RT-0001](../REQ-RT-0001/requirements.md)).

**MUST NOT statements:**

- `DaemonBuilder` MUST NOT offer a hook, callback or configuration that inserts work between start-up steps or reorders them.

### Rationale

Decided in the source document and recorded in [ADR-RT-0001](../../architecture.md): the design lists the five steps ([REQ-RT-0016](../REQ-RT-0016/requirements.md)) and says the crate is a bootstrap, not a framework layer.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspection of the public API of `crates/sc-runtime` finds no `DaemonBuilder` method, callback parameter or `DaemonConfig` field that inserts work between start-up steps or reorders them.

---
