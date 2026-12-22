# `@synaptic-canvas/runtime-ui` Requirements

**ID Range:** REQ-UI-0001  
**Status:** Proposed  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-19  
**Owner:** sc-runtime maintainers  

---

Requirements for the npm package `@synaptic-canvas/runtime-ui` (directory `packages/sc-runtime-ui`). Repo-level requirements are in [`../requirements.md`](../requirements.md). The package is the TypeScript client port of the phase-j UI presentations: generated projects and other apps depend on it and do not copy it. Source: PRD-UI-06 in [`../plans/phase-j/ui-presentations-prd.md`](../plans/phase-j/ui-presentations-prd.md). Every id is binding and is never reused.

## Purpose

Screens call operations through one port, `AppClient`. The package holds that port, the `Host` port, one adapter for each presentation (browser, Tauri desktop window, MCP App View) and a fake client for screen tests. Each adapter returns the sc-command `Envelope` unchanged.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-UI-0001 | Requirements | - |

---

## REQ-UI-0001: One npm package holds the client port, the three adapters and the fake

**Status:** Proposed  
**Version:** 1.0.0  

### Requirement Statement

**MUST statements:**

- The package `@synaptic-canvas/runtime-ui` MUST export one factory returning an `AppClient` for every presentation of the UI.
- The `call` of every `AppClient` the package returns MUST resolve to an `Envelope` for every outcome, including a transport failure.
- `httpClient` MUST send `op` percent-encoded as one segment of the path `/ops/<op>`.
- The TypeScript types `Envelope` and `OpError` MUST be generated from the sc-command schema, not written by hand.

### Rationale

One port and three adapters let the same screens run unchanged as a browser page, a Tauri window and an MCP App View (PRD-UI-06, ANC-013, ANC-015). A call that resolves to an envelope for every outcome keeps one error shape for every presentation (ANC-018). Encoding `op` as one path segment keeps a crafted name inside `/ops/` without validation code (Rand 18 Dec: "isn't this part of how ui clients are built?"). Generated envelope types cannot drift from the daemon's `Envelope` (ANC-019).

### Success Criteria

**Acceptance Criteria:**

- [ ] A vitest run with an injected `fetch` double asserts that `httpClient` posts to `/ops/<op>` with the JSON body, returns the parsed envelope for a 200 and a 4xx response, and, for an `op` containing `/`, `?` and `%`, requests a path with that name as one encoded segment.
- [ ] A vitest run asserts that each adapter resolves to a failure envelope, with its code (`CLIENT.UNREACHABLE` for `httpClient`, `CLIENT.TOOL_ERROR` for `mcpClient` without structured content) and does not reject, when its injected effect (`fetch`, `invoke`, `callServerTool`) rejects or returns no envelope.
- [ ] A vitest run asserts that `tauriClient` passes `{ op, input }` to the command `plugin:sc|call`, `mcpClient` calls the tool named `op` with `.` replaced by `_`, and `fakeClient` returns a failure envelope for an op without a handler.
- [ ] `npm run check:generated` regenerates `src/generated/envelope.ts` from the committed sc-command schema document into a temporary file and fails when it differs from the committed file.
- [ ] `npm ci`, `npm run build`, `npm test` and `npm pack --dry-run` pass, and the packed archive lists only `dist/`, `package.json` and `README.md`.

### Dependencies

**Requires:**

- REQ-CMD-0001
- REQ-CMD-0002

### Product Applicability

**Applies To:**

- the npm package `@synaptic-canvas/runtime-ui`
- the generated `ui/` of a project with `ui` other than `none`

### Implementation Notes

**Key Considerations:**

- `AppClient` has one method, `call<I, O>(op: string, input: I): Promise<Envelope<O>>`; the presentations are the browser, the Tauri window and the MCP App, and the factories are `httpClient`, `tauriClient` and `mcpClient`.
- The package also exports the port `Host` and `fakeClient` for screen tests; both serve PRD-UI-06 and are checked by the criteria above.
- Each factory takes its effect as an argument (`fetch`, Tauri `invoke`, ext-apps `App`), so the package has no runtime dependencies.

### Test Strategy

**Test Types:**

- vitest unit tests with injected doubles and no network
- generated-type drift check in CI

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-06, section 6)
