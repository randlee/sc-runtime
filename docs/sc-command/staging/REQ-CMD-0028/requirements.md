# Requirement: Doctor operation and skip list

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-CMD-0028: Doctor operation and skip list

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-command MUST expose one `doctor` operation through HTTP and MCP.
- The `doctor` operation MUST execute in the daemon every registered Doctor check except those named in the caller-supplied or configured skip list.

### Rationale

- One operation provides access to the daemon’s registered diagnostics through either transport, while the skip list selects checks to omit.

### Success Criteria

- Invoke `doctor` over HTTP and MCP and verify that both reach the same operation.
- Register scripted checks, invoke `doctor` with no skipped checks and with named checks skipped through caller input and configuration, and verify the executed checks in the daemon.
