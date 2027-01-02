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

- sc-runtime’s MCP doctor check MUST report whether the endpoint is mounted, with the connected-client count taken from rmcp’s session manager when it exposes a session count and otherwise from sc-runtime’s own count of connected MCP sessions.
- When rmcp’s session manager exposes no session count, sc-runtime MUST count connected MCP sessions in its `/mcp` mount, incrementing the count when a session opens and decrementing it when that session closes or is dropped.

### Rationale

The doctor operation exposes the MCP endpoint’s state. Owner decision D5a(c), applied in phase-n D17 F12, prefers rmcp’s own session count; rmcp 3.13 exposes none, so sc-runtime keeps the count in its `/mcp` mount. sc-runtime registers its checks internally during run through REQ-CMD-0027, without adding a public item.

### Success Criteria

Controlled mounted and unmounted endpoint states produce the corresponding mounted status. A controlled rmcp count is reported when rmcp exposes one. Otherwise, opening two MCP sessions reports a count of 2, and closing one and dropping the other returns the reported count to 0.
