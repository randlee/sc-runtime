## REQ-RT-0014: The served OpenAPI document declares the runtime's envelopes

**Status:** Active  
**Version:** 1.1.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-003): the component `ScError`
([REQ-CMD-0013](../../../sc-command/requirements.md)) replaces `OpError`.

**MUST statements:**

- `GET /openapi.json` MUST declare `GET /health` with a response whose body schema is the `sc-command` `Envelope`.
- `GET /openapi.json` MUST declare on every operation the failure statuses 400 and 503 that the runtime itself returns, each with the `sc-command` `Envelope` as its body schema, unless the project declared that status for the operation.
- `GET /openapi.json` MUST contain the `sc-command` `Envelope` schema in its components.
- `GET /openapi.json` MUST contain the `sc-command` `ScError` schema in its components.

### Rationale

A client built from the document must expect the bytes the daemon sends ([ANC-003](../../../plans/phase-j/anchors.md)). The runtime itself sends envelopes the project cannot declare: the health route, the rejected `Host` (400) and the request and drain timeouts (503). The project declares its own success and failure responses, so the runtime adds only the statuses a project left out. Related record: [REQ-RUN-0203](../../../requirements.md#req-run-0203).

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test fetches `/openapi.json` from a router with one project route that declares no failure status, and asserts `/health` is declared, the route declares 400 and 503 with the `Envelope` schema, and components hold `Envelope` and `ScError`.
- [ ] The same test with a route that declares its own 400 asserts that declaration is unchanged and 503 is added.
- [ ] A core test validates the real `GET /health` response body against the declared schema.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)
- [REQ-RT-0005](../REQ-RT-0005/requirements.md#req-rt-0005)
- [REQ-RT-0011](../REQ-RT-0011/requirements.md#req-rt-0011)
- [REQ-RT-0021](../REQ-RT-0021/requirements.md#req-rt-0021)

---
