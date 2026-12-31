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

- sc-runtime’s MCP doctor check MUST report whether the endpoint is mounted, with the connected-client count supplied by rmcp when exposed or the count marked unavailable otherwise.

**MUST NOT statements:**

- sc-runtime MUST NOT maintain its own MCP session counter for the MCP doctor check.

### Rationale

The doctor operation exposes the MCP endpoint’s state using only the count available from rmcp. sc-runtime registers its checks internally during run through REQ-CMD-0027, without adding a public item.

### Success Criteria

Controlled mounted and unmounted endpoint states produce the corresponding mounted status. A controlled rmcp count is reported when exposed; otherwise the count is reported as unavailable. Inspection confirms that the check does not maintain a session counter.
