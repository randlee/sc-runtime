# Requirement: Project routes come from an OpenApiRouter that yields the OpenAPI document

**Status:** Active  
**Version:** 1.0.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

---

## REQ-RT-0021: Project routes come from an OpenApiRouter that yields the OpenAPI document

**Status:** Active  

### Requirement Statement

**MUST statements:**

- The routes closure MUST return a `utoipa_axum::OpenApiRouter`.
- `GET /openapi.json` MUST return the OpenAPI document that `split_for_parts` produces from the project's `OpenApiRouter`, with the additions REQ-RT-0014 requires.
- `sc-runtime` MUST mount `GET /openapi.json` without the project registering that route.

**MUST NOT statements:**

- `sc-runtime` MUST NOT define a router type of its own for project routes.

### Rationale

One route registration yields both the router and the OpenAPI document, so the document cannot drift from the routes. What the document declares beyond the project's routes is [REQ-RT-0014](../REQ-RT-0014/requirements.md#req-rt-0014). Split from [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004); the shape is [ADR-RUN-0202](../../../architecture.md#adr-run-0202), and the facts still to verify are held in [ADR-RUN-0203](../../../architecture.md#adr-run-0203).

### Success Criteria

**Acceptance Criteria:**

- [ ] A `DaemonFixture` test registers one project route, fetches `GET /openapi.json`, parses the body as JSON, and asserts the `paths` object contains that route's path.
- [ ] Inspection of `crates/sc-runtime/src` finds the routes closure typed to return `utoipa_axum::OpenApiRouter` and no router type defined by `sc-runtime`.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)
- [REQ-RT-0014](../REQ-RT-0014/requirements.md#req-rt-0014)