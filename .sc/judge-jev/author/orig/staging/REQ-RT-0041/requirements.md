# Requirement: `sc-runtime` contains no endpoint logic of its own

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0041: `sc-runtime` contains no endpoint logic of its own

**Status:** Active  

### Requirement Statement

Endpoint logic is computing a socket path, choosing a default address or
port, parsing an endpoint string, or applying a precedence between endpoint
sources. All of it belongs to the `sc-transport` endpoint resolver
([REQ-RT-0008](../REQ-RT-0008/requirements.md)).

**MUST NOT statements:**

- sc-runtime MUST NOT contain endpoint logic of its own.

### Rationale

If `sc-runtime` computed a socket path or a default on its own, the daemon
could listen where no CLI looks. One resolver in one crate, called by both
binaries with the same inputs, is what makes the CLI find the daemon
([ADR-TRN-0002](../../../sc-transport/architecture.md)). This record was
divided from [REQ-RT-0008](../REQ-RT-0008/requirements.md) version 1.1.0.

### Success Criteria

**Acceptance Criteria:**

- [ ] `grep -rn "daemon\.sock\|127\.0\.0\.1" crates/sc-runtime/src` prints no line outside `#[cfg(test)]` code. The same holds for `SC_ENDPOINT`, because `run` calls `resolve_endpoint_from_env` and does not read the variable.
- [ ] Inspection of `crates/sc-runtime/src`: outside `#[cfg(test)]` code, no code computes a socket path, chooses a default address or port, parses an endpoint string, or orders endpoint sources.

### Implementation Notes

The name `SC_ENDPOINT` does not appear in `sc-runtime`.

### Related Documents

[ADR-TRN-0002](../../../sc-transport/architecture.md).

### Dependencies

**Related:**

- [REQ-RT-0008](../REQ-RT-0008/requirements.md) `run` resolves through `sc-transport`.
