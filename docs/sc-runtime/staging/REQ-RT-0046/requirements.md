# Requirement: MCP endpoint doctor check

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-31
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers

---

## REQ-RT-0046: MCP endpoint doctor check

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- sc-runtime’s MCP doctor check MUST report whether the endpoint is mounted and the connected-client count, using the rmcp session manager’s count when exposed or otherwise the sessions counted by sc-runtime in its MCP mount.

### Rationale

The doctor operation exposes the MCP endpoint’s state without depending on whether rmcp exposes its session count.

### Success Criteria

Controlled mounted and unmounted endpoint states and controlled MCP sessions produce the corresponding mounted status and session count in the check findings. The count source follows rmcp’s available session-count support.
