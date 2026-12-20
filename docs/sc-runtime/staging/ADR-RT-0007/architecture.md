# Decision: `.mcp(...)` sets the rmcp service's cancellation token and host check

**Status:** Approved  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  
**Decision Date:** 2026-12-19  

---

## ADR-RT-0007: `.mcp(...)` sets the rmcp service's cancellation token and host check

**Status:** Approved  

### Related Documents

Accepted: Rand 2026-12-19 approval ('add new http rules record').

Source: Rand 2026-12-19, phase-j (`docs/plans/phase-j/plan.md` decisions P3 and P4, section 6.3 rows for NFR-RT-0001 and ADR-RT-0003; bead run-phase-j.1.1).

**Requirements:**

- [REQ-RT-0010](../REQ-RT-0010/requirements.md)
- [REQ-RT-0012](../REQ-RT-0012/requirements.md)

**Architecture Decisions:**

- [ADR-RT-0006](../ADR-RT-0006/architecture.md)

### Context

[ADR-RT-0003](../../architecture.md) says the rmcp Streamable HTTP service returned by the project's MCP closure is mounted as it is, and NFR-RT-0001 says it is mounted as given. Phase-j needs two things that mounting as given cannot give. First, PRD-UI-02: open `/mcp` streams must end when shutdown begins, or an open MCP client holds the daemon's shutdown. rmcp derives every session and stream token from `StreamableHttpServerConfig::cancellation_token`, so the service ends its streams only if that token is cancelled. Second, PRD-UI-04: once [ADR-RT-0006](../ADR-RT-0006/architecture.md) puts a `Host` check in the router, rmcp's own loopback `Host` check would still reject on `/mcp` a host the configured list allows, so two lists would decide. The forces are: the service must stay unwrapped and not re-exported ([ADR-RUN-0001](../../../architecture.md)); an empty rmcp allowed-hosts list means allow-all, so the empty configuration must not clear rmcp's list; and 0.6.0 daemons must keep their behaviour when nothing is configured.

### Decision

1. `.mcp(...)` sets the rmcp service's `StreamableHttpServerConfig::cancellation_token` to a child of the daemon's drain token.
2. When `DaemonConfig.allowed_hosts` is non-empty, `.mcp(...)` calls `disable_allowed_hosts()` on the rmcp service's configuration, so the router's check alone decides `Host` on `/mcp`.
3. When `DaemonConfig.allowed_hosts` is empty, `.mcp(...)` leaves the rmcp service's allowed hosts as given, which keeps rmcp's loopback default.
4. Nothing else about the service is changed, and it is still not wrapped in an `sc-runtime` type or re-exported.

This supersedes the statement of [ADR-RT-0003](../../architecture.md) that the rmcp service is mounted as it is, for these two settings only.

### Rationale

rmcp already ends every session and stream from one token, so setting that token ends `/mcp` streams with no wrapper and no stream mapping of our own. Turning off rmcp's check only when a list is configured makes one list decide `Host` for every route, while an unconfigured daemon keeps rmcp's loopback protection on `/mcp` exactly as in 0.6.0.

### Consequences

**Positive:**

- Open `/mcp` streams end when shutdown begins, so an MCP client no longer holds the daemon's shutdown.
- With a configured list, one allow-list decides `Host` on `/mcp` and on every other route.
- With no list, `/mcp` keeps rmcp's loopback check, as in 0.6.0.

**Negative:**

- `sc-runtime` now depends on two settings of rmcp's `StreamableHttpServerConfig`, so an rmcp release that changes them breaks `.mcp(...)`.
- With a configured list, `/mcp` on a UDS listener has no `Host` check at all, because the router skips UDS and rmcp's check is off.
- The service is no longer mounted exactly as the project built it; a project that set its own cancellation token or host list on the service has those settings replaced.

### Alternatives Considered

#### Alternative 1: Wrap the rmcp service to cut its streams

**Description:**

Put an `sc-runtime` layer around `/mcp` that ends response bodies at drain.

**Pros:**

- The project's service configuration stays untouched.

**Cons:**

- Adds a wrapper around an rmcp type.
- Duplicates what rmcp's token already does.

**Why Rejected:**

rmcp already derives every session and stream token from its cancellation token, and ADR-RUN-0001 forbids wrapping an rmcp type.

#### Alternative 2: Keep both `Host` checks

**Description:**

Leave rmcp's own check on while the router also checks.

**Pros:**

- No change to the service's configuration.

**Cons:**

- rmcp's loopback default rejects hosts the configured list allows.

**Why Rejected:**

Two lists would decide `/mcp`, so a configured host could still be refused there.

#### Alternative 3: Copy the configured list into rmcp, or clear rmcp's list when none is configured

**Description:**

Set rmcp's allowed hosts from `DaemonConfig.allowed_hosts` in every case.

**Pros:**

- One source for the list.

**Cons:**

- An empty rmcp list means allow-all.

**Why Rejected:**

With no list configured it would remove rmcp's loopback default, changing 0.6.0 behaviour.