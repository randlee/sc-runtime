## REQ-RT-0013: Built UI served below the routes with an SPA fallback

**Status:** Proposed  
**Version:** 1.0.0  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** Rand Lee  

### Requirement Statement

**MUST statements:**

- When `DaemonConfig.ui_dir` is set, the router MUST answer a GET request that no project route, `/mcp`, `/health`, `/metrics` or `/openapi.json` matches with the file at that path below `ui_dir`.
- When `DaemonConfig.ui_dir` is set, the router MUST answer a GET request that matches no route and no file below `ui_dir` with the `index.html` in `ui_dir`.
- When `DaemonConfig.ui_dir` is unset, the router MUST route exactly as without this field.

**MUST NOT statements:**

- When `DaemonConfig.ui_dir` is set, the router MUST NOT answer a non-GET request that no route matches with `index.html`.

### Rationale

The browser presentation needs the daemon to serve the UI from one origin ([ANC-013](../../../plans/phase-j/anchors.md)); the HTTP UI is optional per app ([ANC-022](../../../plans/phase-j/anchors.md)), so unset changes nothing. The file serving uses tower-http, not hand-written code. A relative `ui_dir` is rejected at startup under [REQ-RT-0031](../REQ-RT-0031/requirements.md), so a set `ui_dir` here is always absolute. The routes it sits below are those of REQ-RT-0004.

### Success Criteria

**Acceptance Criteria:**

- [ ] A core test with a temporary directory holding `index.html` and `assets/app.js` asserts `GET /assets/app.js` returns the file and `GET /widgets/42` returns `index.html`.
- [ ] The same test asserts `POST /ops/unknown` returns 405, and `/health`, `/openapi.json`, `/metrics` and a project `POST` route are not answered by the fallback.
- [ ] A core test asserts an unset `ui_dir` leaves routing unchanged.
- [ ] A test with a project router that has its own fallback and `ui_dir` set pins the observed axum 0.8 behaviour, and the sprint records it in this record.
- [ ] An adapter test starts `DaemonFixture` on `tcp:127.0.0.1:0` with `ui_dir` set and asserts a reqwest request gets `index.html`.

### Dependencies

**Related:**

- [REQ-RT-0004](../REQ-RT-0004/requirements.md#req-rt-0004)
- [REQ-RT-0011](../REQ-RT-0011/requirements.md#req-rt-0011)
- [REQ-RT-0031](../REQ-RT-0031/requirements.md#req-rt-0031)

---
