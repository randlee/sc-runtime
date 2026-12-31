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

- sc-command MUST expose the `system.doctor` operation through HTTP at `/ops/system.doctor`.
- sc-command MUST expose the `system.doctor` operation through MCP as `system_doctor`.
- The `system.doctor` operation MUST execute in the daemon every registered Doctor check except those named in the union of the configured skip list passed at registry construction by daemon composition and the caller skip list supplied in the operation input.

### Rationale

- One operation provides access to the daemon’s registered diagnostics through either transport, while the skip list selects checks to omit. The CLI command remains `doctor`, owned by REQ-RUN-0720.

### Success Criteria

- Invoke HTTP `/ops/system.doctor` and MCP `system_doctor` and verify that each reaches `system.doctor`.
- Register deterministic scripted checks; supply different configured and caller skip lists, including a shared name, and verify that exactly the registered checks outside their union execute in the daemon.
