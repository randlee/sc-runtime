# `@synaptic-canvas/runtime-ui` Requirements

**ID Range:** REQ-UI-0001 through REQ-UI-0011
**Status:** Proposed  
**Created:** 2026-12-19  
**Last Updated:** 2026-12-31
**Owner:** sc-runtime maintainers  

---

Requirements for the npm package `@synaptic-canvas/runtime-ui` (directory `packages/sc-runtime-ui`). Repo-level requirements are in [`../requirements.md`](../requirements.md). The package is the TypeScript client port of the phase-j UI presentations: generated projects and other apps depend on it and do not copy it. Source: PRD-UI-06 in [`../plans/phase-j/ui-presentations-prd.md`](../plans/phase-j/ui-presentations-prd.md). Every id is binding and is never reused.

## Purpose

Screens call operations through one port, `AppClient`. The package holds that port, the `Host` port, one adapter for each presentation (browser, Tauri desktop window, MCP App View) and a fake client for screen tests. Each adapter returns the sc-command `Envelope` unchanged.

## ID Ranges

| Range | Area | Scope |
|---|---|---|
| REQ-UI-0001 | Requirements: client port and adapters | - |
| REQ-UI-0002 | Requirements: client wire types (split from REQ-UI-0001) | - |
| REQ-UI-0003 through REQ-UI-0011 | Requirements: AI panel `./ai` entry point (phase-n, in `staging/`) | - |

---

## REQ-UI-0001: One npm package holds the client port, the three adapters and the fake

**Status:** Proposed  
**Version:** 1.2.0
**Last Updated:** 2026-12-31

### Requirement Statement

Amended 2026-12-31 (phase-n D14, D12 (1)): the `./ai` entry point adds Nuxt UI as an optional peer dependency ([REQ-UI-0003](staging/REQ-UI-0003/requirements.md)); this record's statements are unchanged.

**MUST statements:**

- The package `@synaptic-canvas/runtime-ui` MUST export one factory returning an `AppClient` for every presentation of the UI.
- The `call` of every `AppClient` the package returns MUST resolve to an `Envelope` for every outcome, including a transport failure.
- `httpClient` MUST send `op` percent-encoded as one segment of the path `/ops/<op>`.

### Rationale

One port and three adapters let the same screens run unchanged as a browser page, a Tauri window and an MCP App View (PRD-UI-06, ANC-013, ANC-015). A call that resolves to an envelope for every outcome keeps one error shape for every presentation (ANC-018). Encoding `op` as one path segment keeps a crafted name inside `/ops/` without validation code (Rand 18 Dec: "isn't this part of how ui clients are built?"). The wire types the adapters return are REQ-UI-0002.

### Success Criteria

**Acceptance Criteria:**

- [ ] A vitest run with an injected `fetch` double asserts that `httpClient` posts to `/ops/<op>` with the JSON body, returns the parsed envelope for a 200 and a 4xx response, and, for an `op` containing `/`, `?` and `%`, requests a path with that name as one encoded segment.
- [ ] A vitest run asserts that each adapter resolves to a failure envelope, with its code (`CLIENT.UNREACHABLE` for `httpClient`, `CLIENT.TOOL_ERROR` for `mcpClient` without structured content) and does not reject, when its injected effect (`fetch`, `invoke`, `callServerTool`) rejects or returns no envelope.
- [ ] A vitest run asserts that `tauriClient` passes `{ op, input }` to the command `plugin:sc|call`, `mcpClient` calls the tool named `op` with `.` replaced by `_`, and `fakeClient` returns a failure envelope for an op without a handler.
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
- Each factory takes its effect as an argument (`fetch`, Tauri `invoke`, ext-apps `App`), so the package's only dependency is `@synaptic-canvas/sc-error`, from which it imports the type `ScError` and the guard `isScError` (REQ-UI-0002). `isEnvelope` accepts a failure only when `isScError(failure.error)` is true; a malformed failure takes the existing not-an-Envelope path. Amended 2026-12-27 (phase-m, ruling run-phase-m.48 (b), D76): this note formerly said the package imports only the type `ScError` and no runtime value.

### Test Strategy

**Test Types:**

- vitest unit tests with injected doubles and no network

### Related Documents

**Design Documents:**

- [ui-presentations-prd.md](../plans/phase-j/ui-presentations-prd.md) (PRD-UI-06, section 6)

---

## REQ-UI-0002: The client's wire types come from the sc-command schema and sc-error-ts

**Status:** Proposed
**Version:** 1.1.0

### Requirement Statement

**MUST statements:**

- The TypeScript type `Envelope` MUST be generated from the sc-command schema, not written by hand.
- The `error` of a failure `Envelope` MUST have the type `ScError` imported from sc-error-ts.
- `packages/sc-runtime-ui/src/index.ts` MUST re-export `ScError` from sc-error-ts with `export type`.

### Rationale

Generated envelope types cannot drift from the daemon's `Envelope` (ANC-019). Failed operations are typed with sc-error-ts's `ScError` (REQ-SET-0002), because the CLI, HTTP and MCP return the sc-error/1 document in place of the `OpError` wire form and the npm UI package moves in the same phase (phase-m ANC-003, ANC-008). Split from REQ-UI-0001, 2026-12-27. Amended 2026-12-27 (decision D17): the generated envelope file's structurally equal schema type is allowed. Re-exporting `ScError` from the package entry lets a consumer name its envelope's error without a second import of sc-error-ts; a type-only export adds no runtime value. Amended 2026-12-27 (decision D85): added the `ScError` type re-export.

### Success Criteria

**Acceptance Criteria:**

- [ ] `npm run check:generated` regenerates `src/generated/envelope.ts` from the committed sc-command schema document into a temporary file and fails when it differs from the committed file.
- [ ] A `tsc --noEmit` type test assigns the `error` of a failure `Envelope` to a variable of sc-error-ts's `ScError` and passes, and `src` declares no error type of its own outside `src/generated/envelope.ts`; that generated file may contain a schema type structurally equal to `ScError` (decision D17).
- [ ] A `tsc --noEmit` type test imports `ScError` from `@synaptic-canvas/runtime-ui`, assigns a value of it to sc-error-ts's `ScError` and a value of sc-error-ts's `ScError` to it, and passes; `packages/sc-runtime-ui/src/index.ts` contains `export type { ScError }` from sc-error-ts (decision D85).

### Dependencies

**Requires:**

- REQ-UI-0001
- REQ-SET-0002

### Test Strategy

**Test Types:**

- generated-type drift check in CI
- TypeScript type test
