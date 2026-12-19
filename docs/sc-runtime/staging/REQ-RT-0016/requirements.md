## REQ-RT-0016: The fixed start-up order of `run`

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

The start-up steps, in order:

1. Take the `DaemonConfig` passed to `builder` ([REQ-RT-0018](../REQ-RT-0018/requirements.md)) and reject a relative `ui_dir` ([REQ-RT-0031](../REQ-RT-0031/requirements.md)), before the lock and the stores.
2. Resolve the instance root (the per-user directory for `app`, or the one supplied explicitly) and take an OS exclusive lock on `<instance-root>/daemon.lock`.
3. Call the stores closure exactly once and await its result.
4. Assemble the router ([REQ-RT-0020](../REQ-RT-0020/requirements.md)).
5. Bind through `sc-transport` (built with its `server` feature) and serve the merged router until SIGINT or SIGTERM. For a UDS endpoint, `bind` acquires and retains the endpoint-scoped lock required by REQ-TRN-0004 before it inspects or replaces the socket. v0.1 binds exactly one listener. `TransportConfig` is `#[non_exhaustive]` and has no `additional_endpoints` field. It is one `axum::Router`, served on that listener.

`<instance-root>` is the per-application, per-user directory resolved by sc-transport, or an explicitly supplied path; its default location is undecided ([REQ-TRN-0002](../../../sc-transport/requirements.md)). How `run` obtains the instance root and the bind endpoint is [REQ-RT-0008](../../requirements.md). `sc-transport` can bind either a Unix domain socket or a TCP address ([REQ-TRN-0003](../../../sc-transport/requirements.md)). Endpoint text is resolved before the lock so an invalid endpoint does not open stores or take the lock. Signal streams are registered before bind.

**MUST statements:**

- `run` MUST perform each start-up step, in its listed order.

**MUST NOT statements:**

- `run` MUST NOT call the stores closure before it holds the instance lock.
- `run` MUST NOT bind the listener before every start-up step from 1 to 4 has succeeded.

### Rationale

The order is the safety property: the lock comes before the stores so a second daemon never opens the local database, and binding comes last so no request is accepted before it can be served.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test in `crates/sc-runtime` builds a daemon whose stores, routes and MCP closures each append their name to a shared list, runs it on a tempdir instance root, and asserts the list has exactly three entries, that the first is `stores`, that the other two are `routes` and `mcp` in either order, and that `<instance-root>/daemon.lock` existed and was locked when the stores closure ran.
- [ ] On Unix, a first daemon uses instance root `R1` and UDS override `S`. A second daemon uses distinct root `R2` and the same override `S`; its startup fails safely, the first daemon remains reachable through `S`, and the failed startup and cleanup do not remove `S`.

---
