## REQ-RT-0012: `/mcp` uses one `Host` check

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.allowed_hosts` is non-empty, `.mcp(...)` MUST turn off the rmcp service's own allowed-hosts check, so that the router check of [REQ-RT-0011](../REQ-RT-0011/requirements.md) alone decides for `/mcp`.
- When `DaemonConfig.allowed_hosts` is empty, `.mcp(...)` MUST leave the rmcp service's allowed hosts as given, which keeps rmcp's loopback default.

### Rationale

rmcp checks `Host` on `/mcp` against loopback names by default, so a proxied public name gets 403 there even when the router accepts it. Two checks with two lists would disagree. An empty rmcp list means allow-all, so the empty case must not clear it.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with an empty list sends `/mcp` a request with `Host: evil.example` and asserts rmcp's 403.
- [ ] A core test with a non-empty list containing a public name sends `/mcp` a request with that `Host` and asserts it reaches the rmcp handler.

### Dependencies

**Related:**

- [REQ-RT-0011](../REQ-RT-0011/requirements.md)
- [ADR-RT-0003](../../architecture.md)
- [NFR-RT-0001](../../requirements.md)

---
