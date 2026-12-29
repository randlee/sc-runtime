# Decision: The daemon's Host admission check lives in the sc-runtime router

**Status:** Approved  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  
**Decision Date:** 2026-12-19  

---

## ADR-RT-0006: The daemon's Host admission check lives in the sc-runtime router

**Status:** Approved  

### Related Documents

Accepted: Rand 2026-12-19 approval ('add new http rules record').

Source: Rand 2026-12-19, phase-j (`docs/plans/phase-j/plan.md` decisions P1 and P4, section 6 rows for ADR-TRN-0005 and REQ-RT-0011; bead run-phase-j.1.1).

**Requirements:**

- [REQ-RT-0011](../REQ-RT-0011/requirements.md)
- [REQ-RT-0012](../REQ-RT-0012/requirements.md)

### Context

PRD-UI-03 asks for a `Host` allow-list on a TCP listener, because a browser page reached through a rebound DNS name can call a loopback TCP daemon. [ADR-TRN-0005](../../../sc-transport/architecture.md) point 4 defers every `Host` check and says adding one needs a later ADR that names it; this is that ADR. The forces are: `sc-transport` binds and connects and does not know application envelopes, while the sc-runtime router already owns every middleware layer (request timeout, request tracking, `/mcp` mounting); rmcp already checks `Host` on `/mcp` only, with a loopback default, and an empty rmcp list means allow-all; a UDS socket file is not reachable through DNS, so DNS rebinding does not apply to it (ADR-TRN-0005 point 1); and 0.6.0 daemons must keep their behaviour when nothing is configured.

### Decision

1. The `Host` check lives in sc-runtime's router and is configured by `DaemonConfig.allowed_hosts: Vec<String>`. `sc-transport` is unchanged.
2. When `allowed_hosts` is empty (the default), the router performs no `Host` check, and rmcp keeps its loopback default on `/mcp`.
3. When `allowed_hosts` is non-empty and the listener is TCP, sc-runtime checks the `Host` of every request on every route. An entry is `host` (any port) or `host:port`. A request whose `Host` matches no entry gets HTTP 400 with a failure envelope whose `error` is an sc-error/1 document with code `RUNTIME.HOST_REJECTED` and class `INVALID_INPUT`.
4. On a UDS listener no `Host` check runs, whatever `allowed_hosts` holds.

This supersedes [ADR-TRN-0005](../../../sc-transport/architecture.md) point 4 for the `Host` check only; bearer tokens and `Origin` checks stay deferred there. For the `Host` check only, it also supersedes "served unchanged" in [ADR-RUN-0202](../../../architecture.md) point 1 and [ADR-RT-0001](../ADR-RT-0001/architecture.md) point 5.

### Rationale

The router is where every other request-level rule already lives, so the check needs no new layer and no change to `sc-transport`. A configuration field is data, not code. Keeping the empty list as "no check" preserves 0.6.0 behaviour. Skipping the check on UDS follows from ADR-TRN-0005 point 1: a socket file is protected by its permission bits and cannot be reached through a rebound name.

### Consequences

**Positive:**

- One configured list decides admission for every route on a TCP listener, including project routes rmcp never sees.
- `sc-transport` and UDS listeners keep their current behaviour.
- A daemon with no `allowed_hosts` behaves exactly as 0.6.0 did.

**Negative:**

- With the default empty list, project routes on a TCP listener still accept any `Host`; protection needs the project to configure the list.
- A rejected request gets HTTP 400 with class `INVALID_INPUT`, not 403, because sc-command's class-to-status table has no 403 class.
- Bearer tokens and `Origin` checks are still absent, so a client that sends an allowed `Host` is admitted without authentication.

### Alternatives Considered

#### Alternative 1: Check `Host` in `sc-transport`

**Description:**

The transport crate rejects connections or requests by `Host` while binding and serving.

**Pros:**

- The check sits next to the listener.

**Cons:**

- `sc-transport` would have to build application failure envelopes.

**Why Rejected:**

`sc-transport` binds and connects and does not know application envelopes; the router already owns every middleware layer.

#### Alternative 2: Rely on rmcp's own `Host` check

**Description:**

Keep only rmcp's built-in check on `/mcp`.

**Pros:**

- No new code in sc-runtime.

**Cons:**

- Project routes stay unchecked.
- An empty rmcp list means allow-all.

**Why Rejected:**

It covers `/mcp` only, so it cannot satisfy PRD-UI-03 for the project's routes.

#### Alternative 3: A new error class answered with HTTP 403

**Description:**

Add a forbidden class to the failure envelope for rejected hosts.

**Pros:**

- The status code names the refusal precisely.

**Cons:**

- Adds a class to sc-command's class-to-status table.

**Why Rejected:**

sc-command's class-to-status table has no 403 class, and the plan adds no new class; `INVALID_INPUT` with a dedicated code identifies the case.

#### Alternative 4: Keep the check deferred

**Description:**

Leave ADR-TRN-0005 point 4 in force and add no `Host` check.

**Pros:**

- No change.

**Cons:**

- A loopback TCP daemon stays open to DNS rebinding.

**Why Rejected:**

PRD-UI-03 requires the allow-list for browser and desktop presentations on TCP.