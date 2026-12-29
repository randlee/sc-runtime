# Decision: The sc-runtime router ends project event streams, serves the UI fallback and rewrites malformed-input rejections

**Status:** Approved  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  
**Decision Date:** 2026-12-19  

---

## ADR-RT-0008: The sc-runtime router ends project event streams, serves the UI fallback and rewrites malformed-input rejections

**Status:** Approved  

### Related Documents

Accepted: Rand 2026-12-19 approval ('add new http rules record').

Source: Rand 2026-12-19, phase-j (`docs/plans/phase-j/plan.md` decisions P1, P3, P5 and P19, section 6 rows for REQ-RT-0010, REQ-RT-0013 and REQ-RUN-0203; bead run-phase-j.1.1).

**Requirements:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md)
- [REQ-RT-0010](../REQ-RT-0010/requirements.md)
- [REQ-RT-0013](../REQ-RT-0013/requirements.md)

**Architecture Decisions:**

- [ADR-RT-0001](../ADR-RT-0001/architecture.md)

### Context

[ADR-RUN-0202](../../../architecture.md) point 1 and [ADR-RT-0001](../ADR-RT-0001/architecture.md) point 5 say the one `axum::Router` is served unchanged, and [ADR-RT-0003](../../architecture.md) says the project's `OpenApiRouter` is mounted as it is. Phase-j needs the router to change what some project requests get back. PRD-UI-02: an open `text/event-stream` response of a project route must end when shutdown begins, or one browser client holds the daemon's shutdown; rmcp ends `/mcp` streams by itself ([ADR-RT-0007](../ADR-RT-0007/architecture.md)), but project routes have no such token. PRD-UI-05: the daemon serves the built UI with an SPA fallback below the project's routes. PRD section 6: every presentation returns an envelope, but axum's extractor rejections (for example `JsonRejection`) are `text/plain` 4xx responses. The forces are: no wrapper type or custom extractor ([ADR-RUN-0001](../../../architecture.md), NFR-RUN-0003); no edit to every template route; other response bodies keep the existing drain bound (REQ-RT-0005); and the reserved routes keep priority over everything the router adds.

### Decision

1. The router maps every project-route response whose media type is `text/event-stream` to a body that ends when the drain token is cancelled (`take_until(drain.cancelled_owned())`). Other bodies and `/mcp` are left alone.
2. When `DaemonConfig.ui_dir` is set, the router's fallback is tower-http `ServeDir` on that directory with `index.html` as its own fallback. Project routes, `/mcp`, `/health`, `/metrics` and `/openapi.json` match first, and an unmatched non-GET request gets 405.
3. The router turns any project-route 4xx response whose `content-type` is not `application/json` into a failure envelope whose `error` has class `INVALID_INPUT` and code `INPUT.INVALID`, with the rejection text as its message. A project route's own JSON 4xx and `/mcp` are left alone.

This supersedes, for these three cases only, "served unchanged" in [ADR-RUN-0202](../../../architecture.md) point 1 and [ADR-RT-0001](../ADR-RT-0001/architecture.md) point 5, and "mounted as they are" for the router in [ADR-RT-0003](../../architecture.md).

### Rationale

Each case is met by a router layer that already fits the router's role (it owns every middleware layer) and needs no wrapper type, no custom extractor and no change to template routes. Mapping only event streams leaves every other body under the existing drain bound. Placing the UI as the fallback keeps every route and reserved path ahead of it.

### Consequences

**Positive:**

- An open project event stream no longer holds the daemon's shutdown.
- A generated daemon serves its built UI from the same listener, with client-side routes falling back to `index.html`.
- Malformed input on HTTP returns an envelope with class `INVALID_INPUT` and code `INPUT.INVALID`, as REST, MCP and the CLI already do for other failures.

**Negative:**

- Project responses are no longer byte-for-byte what the project's handlers produced in these three cases.
- Every daemon links tower-http's `fs` module, adding `mime_guess`, `httpdate`, `http-range-header` and `percent-encoding` (a stated departure from Hexide default 11).
- The `INPUT.INVALID` message is the rejection text, so it differs between HTTP and MCP; only class and code are the contract.

### Alternatives Considered

#### Alternative 1: A custom extractor or axum-extra `WithRejection` for malformed input

**Description:**

Change how template routes extract JSON so rejections are envelopes.

**Pros:**

- The handler controls its own rejection.

**Cons:**

- Every route must be edited.
- A custom extractor is a wrapper type.

**Why Rejected:**

It needs every template route edited and adds a type NFR-RUN-0003 rules out; the router layer needs no template change.

#### Alternative 2: Wrap or bound every response body at drain

**Description:**

Cut all project bodies, not only event streams, when shutdown begins.

**Pros:**

- One rule for all bodies.

**Cons:**

- Truncates ordinary JSON responses in flight.

**Why Rejected:**

Other bodies already have the drain bound of REQ-RT-0005; only event streams stay open indefinitely.

#### Alternative 3: Serve the UI behind a cargo feature

**Description:**

Compile `ui_dir` and tower-http `fs` only when a feature is on.

**Pros:**

- Daemons without a UI do not link `fs`.

**Cons:**

- Needs a cfg'd field, an error path for a set field without the feature, and template conditionals.

**Why Rejected:**

Dropping the feature is the smaller choice; the cost is the stated default-11 departure.

#### Alternative 4: Keep the router unchanged

**Description:**

Leave ADR-RUN-0202 point 1 literal and add none of the three layers.

**Pros:**

- The router is exactly what the project built.

**Cons:**

- Open streams hold shutdown, no UI is served, and malformed input returns plain text.

**Why Rejected:**

PRD-UI-02, PRD-UI-05 and PRD section 6 cannot then hold.