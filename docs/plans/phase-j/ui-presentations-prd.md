---
title: "One core, three presentations: desktop, browser and MCP App for sc-runtime apps"
status: Proposed
owner: Rand Lee
authored: 2026-12-17
repos: [randlee/sc-runtime, randlee/beads-task-issue-tracker]
baselines:
  sc-runtime: develop@0f9a6b26 (0.6.0 on develop, unreleased: crates.io has 0.5.2 and there is no v0.6.0 tag as of 2026-12-17; phase-i merged)
  btit: develop@8dd8499
plans:
  sc-runtime: docs/plans/phase-j/plan.md (in randlee/sc-runtime)
  btit: docs/plans/phase-c/plan-phase-c.md (in randlee/beads-task-issue-tracker)
---

# One core, three presentations

## 1. Summary

An sc-runtime app's operations are written and tested once, in `service` and `api-types`. The same web UI then runs in three presentations:

| Presentation | Who uses it | How it reaches the operations |
|---|---|---|
| **Desktop** (Tauri) | The user, as a local tool | A Tauri window that attaches to a running daemon, or hosts one in its own process |
| **Browser** | The user or a team, remotely | The daemon serves the built UI and `/ops/*` on one origin; sign-in is done by a proxy in front |
| **MCP App** | The user inside a chat host, and the model | A View rendered by the host; it calls the same operations as MCP tools, proxied by the host |

The presentations do not have to run together. Each one is optional per app.

The work runs in two repositories at once. sc-runtime builds the reusable parts and the scaffold options (sc-runtime phase-j). btit moves onto sc-runtime 0.6.0 now (released first; see D11) and finishes its migration when phase-j is released (btit phase-c, then phase-d).

## 2. Why

- **Rand needs 10 to 20 apps with the same pattern.** Each has CLI, HTTP and MCP on the same operations already (REQ-RUN-0201). A UI is the missing surface, and hand-building it per app repeats the drift seen in btit.
- **btit shows the cost of a second backend.** Its web mode is a Node backend separate from the Rust one: 11 routes against 65 Tauri commands, `bd` only, no `br`, and labels, dependencies and relations unavailable on the web. `pnpm build` ships no server, so web mode runs only under `nuxt dev`.
- **btit's web backend allows shell injection.** `server/utils/bd-executor.ts` builds a shell string and passes it to `exec`. A crafted `assignee` query value ran an arbitrary command in a sandbox test on 2026-12-16. Titles, descriptions and ids are also unsafe. btit is planned to run on an Azure VM behind Entra, where any signed-in user could run commands on the VM.

## 3. Goals

1. **G1 One core.** Operations exist once, in `service`, with their types in `api-types`. No presentation adds an operation or a backend of its own.
2. **G2 One UI.** Screens are written once and depend on one client port. The code that differs per presentation is one adapter and one shell.
3. **G3 Scaffolded.** A new app gets the UI and any of the three presentations from wizard answers, with whole-file include or exclude (REQ-RUN-0303).
4. **G4 Tested once.** Operation behaviour is tested in Rust once. Screens are tested once against a fake client. Each presentation adds only a parity check and a smoke test.
5. **G5 btit is the first consumer.** btit runs all three presentations on sc-runtime, and its Node backend is deleted.

## 4. Non-goals

- Sessions, user accounts or authentication inside the daemon. sc-runtime keeps excluding them; a proxy signs users in.
- A custom Rust attribute (`#[operation]`) in this PRD's scope. See decision D5.
- Real-time collaboration, push to MCP Views, or any data path from a View other than tool calls.
- claude.ai or ChatGPT as MCP App hosts. They need a public HTTPS `/mcp` with authentication.
- A mobile build of the desktop shell.
- Changes to storage, cron, invoke or Monty.

## 5. Architecture

```text
 Desktop (Tauri)          Browser                  MCP App (View in a chat host)
      |                      |                               |
  tauri adapter          http adapter                   mcp adapter
      \______________ ui/: shared screens + AppClient port _____/
      |                      |                               |
 one Tauri command      fetch /ops/<op>               host proxies tools/call
 -> sc-transport client      |                               |
      \______________________|_______________________________/
                             v
                    daemon (sc-runtime)
          /ops/* routes, /mcp tools, built UI files
                             v
                    service + api-types  (each operation, written and tested once)
                             v
                    stores, or a wrapped CLI (btit: bd / br)
```

The dependency rule holds: screens depend on the port, adapters implement it, and each shell's entry point is the composition root that picks the adapter.

## 6. The shared contract

btit and sc-runtime work against this contract at the same time, so it is fixed by this PRD and changes only by amending it.

| Item | Contract |
|---|---|
| Operation name | Dotted, lower case: `<noun>.<verb>`, e.g. `issue.list`, `widget.create` |
| HTTP route | `POST /ops/<operation>` with the JSON input as the body. This is the route shape the template already generates. |
| Result | The sc-command `Envelope`: `{"version","ok","data","error"}`. Every presentation returns it unchanged. |
| MCP tool name | The operation name with `.` replaced by `_`, e.g. `issue_list` |
| MCP tool result | The envelope in `structured_content`, plus a short text fallback, as `into_mcp` does today |
| Client port | `AppClient.call<I, O>(op: string, input: I): Promise<Envelope<O>>`. No other method. |
| Optional host port | `Host` with optional capabilities (file picker, open in an external app, updater). The UI hides a feature whose capability is absent. |
| Desktop bridge | One Tauri command, `call(op, input)`, which forwards to the daemon through the sc-transport client and returns the envelope as JSON |
| Types | TypeScript input and output types are generated from the daemon's `openapi.json`, never written by hand |

## 7. Requirements

### 7.1 sc-runtime (phase-j)

| Id | Requirement |
|---|---|
| PRD-UI-01 | The daemon can be stopped from code: `run()` accepts or returns a shutdown handle, public, not test-only. |
| PRD-UI-02 | Long-lived responses (SSE, streaming) end when shutdown begins, so a daemon with a connected browser stops within the normal drain time. Measured 2026-12-16: one open SSE client made shutdown take 31 s and return `RUNTIME.SERVE_FAILED`. |
| PRD-UI-03 | A TCP listener can check the `Host` header against a configured allow-list. The allow-list is configuration, not code. |
| PRD-UI-04 | `/mcp` accepts the same configured host names, so a proxied public name works. rmcp 3.13's default allows loopback only. |
| PRD-UI-05 | The generated daemon serves the built UI files with an SPA fallback, below the project's routes. `/ops/*`, `/mcp`, `/health` and `openapi.json` keep priority. Use an existing crate (tower-http) rather than hand-written file serving. |
| PRD-UI-06 | One published TypeScript package holds `AppClient`, `Envelope`, the `Host` port and the three adapters (http, tauri, mcp). Generated apps and btit depend on it; they do not copy it. |
| PRD-UI-07 | One reusable Rust crate holds the desktop shell's logic: attach to a running daemon, or host one in-process when `daemon.lock` is free; the generic `call` command; clean shutdown on window close via PRD-UI-01. |
| PRD-UI-08 | MCP App support: a `ui://` resource with `text/html;profile=mcp-app`, `_meta.ui.resourceUri` on the tool that opens it, and the View built as one self-contained HTML file. Helpers live in one crate, not in each app. |
| PRD-UI-09 | Two wizard answers: `ui` = `none` (default) \| `web` \| `web-desktop`, and `mcp_app` = `false` (default) \| `true`, which requires `mcp` and a `ui` other than `none`. Each includes or excludes whole files. |
| PRD-UI-10 | The generated project includes the parity test (section 9) and a type-drift check that fails when `openapi.json` and the generated TypeScript types disagree. |
| PRD-UI-11 | The template CI matrix covers each new answer combination that changes the file set. |
| PRD-UI-12 | A project generated with `ui` = `none` and `mcp_app` = `false` passes the template matrix with the same answers as 0.6.0 and has no UI or MCP App files. (Revised 19 Dec 2026: byte identity cannot hold once track A rewrites the template and ruling run-phase-j.7 uses `#[cfg(feature)]`.) |

### 7.2 btit (phase-c, in parallel with sc-runtime phase-j)

| Id | Requirement |
|---|---|
| PRD-UI-20 | The shell injection is closed first, before any other btit work and before any Azure hosting: argument arrays (`execFile`), never a shell string. |
| PRD-UI-21 | btit's operations move out of the Tauri crate into a framework-free `service` crate with an `api-types` crate, matching the sc-runtime template's layout. The bd and br backends stay behind the existing `btit-beads` traits. |
| PRD-UI-22 | A btit daemon on published sc-runtime 0.6.0 (D11) serves every operation on `/ops/*` and `/mcp`, and serves the built UI. btit has no database of its own; it uses the `none` layout. Blocking backend calls run on tokio's blocking pool. |
| PRD-UI-23 | The frontend calls operations only through `AppClient`. `isTauri()` checks and "only available in the desktop app" errors in `bd-api.ts` are removed; desktop-only features go behind the `Host` port. |
| PRD-UI-24 | Browser mode uses the btit daemon. `server/` (the Node backend) is deleted. |
| PRD-UI-25 | The desktop keeps working throughout. Until PRD-UI-07 ships, it may keep its existing Tauri commands; each one calls the `service` function, never its own copy of the logic. |

### 7.3 btit (phase-d, after sc-runtime phase-j is released)

| Id | Requirement |
|---|---|
| PRD-UI-30 | The desktop uses the sc-runtime desktop crate (PRD-UI-07). The per-operation Tauri commands are deleted. |
| PRD-UI-31 | btit uses the published TypeScript package (PRD-UI-06) and generated types (PRD-UI-10). Any interim copy from phase-c is deleted. |
| PRD-UI-32 | btit ships an MCP App View for issue browsing, for Claude Desktop, packaged as a desktop extension (`.mcpb`). |
| PRD-UI-33 | The Azure deployment runs the daemon on loopback behind the Entra proxy, with the `Host` allow-list (PRD-UI-03) set to the public name. |

## 8. Parallel work and the gate between the plans

```text
sc-runtime phase-j:  runtime fixes -> UI serving, TS package, desktop crate, MCP App helpers -> template options -> release 0.7.0
btit phase-c:        injection fix -> service extraction -> daemon on 0.6.0 + AppClient -> delete server/
                                                                                             |
btit phase-d:                                          (gate: sc-runtime 0.7.0 published) ---+-> desktop crate, TS package, MCP App, Azure
```

- btit phase-c depends only on published sc-runtime 0.6.0 and on section 6. It does not wait for phase-j. The injection fix, the service extraction and the frontend's move to `AppClient` need no sc-runtime release; only the daemon sprint waits for 0.6.0 on crates.io (D11).
- If btit phase-c needs the TypeScript port before PRD-UI-06 is published, it keeps the port in one file that phase-d deletes (PRD-UI-31). It does not write a second copy of any adapter logic that phase-j owns.
- A gap btit finds in sc-runtime is filed as an sc-runtime issue and planned in phase-j, not patched in btit.
- btit phase-d starts when sc-runtime 0.7.0 (or the phase-j release version) is published.

## 9. Tests

| Layer | Test | Runs |
|---|---|---|
| Operations | Rust tests on `service` functions | Once per app |
| Screens | Component tests against a fake `AppClient` | Once per app |
| Adapters | One list of operations through the http and mcp adapters against the same test daemon; envelopes must match | Per adapter |
| Desktop bridge | The same list through the function behind the Tauri `call` command, with no window | Once |
| Types | Regenerate from `openapi.json`; fail if the result differs | Every build |
| Shells | Start, load the first screen, call one operation | Per shell |

All tests follow Hexide default 19 (no real time, sleeps or polling; a hang guard only).

## 10. Decisions

| # | Decision | Status |
|---|---|---|
| D1 | The UI calls existing operations through one port; no UI-specific backend | Proposed in the 2026-12-16 design, accepted by Rand for planning on 2026-12-17 |
| D2 | The desktop is a daemon client and hosts the daemon when none runs | As D1 |
| D3 | The daemon serves the UI files; one origin | As D1 |
| D4 | The MCP App reaches operations only through tools; the direct data plane in `mcp-app-layer-prd.md` is deferred | As D1 |
| D5 | No custom Rust attribute; TypeScript types come from `openapi.json`. Amended 19 Dec 2026 (Rand, phase-j A7): one typed function, `Ops::add::<Req, Resp, _, _>(name, surfaces, handler)` in sc-command, builds route, tool and CLI command through the libraries' builders; it is a function, not an attribute or macro. An `#[operation]` attribute stays out. | Open: Rand to confirm |
| D6 | Scaffold frontend stack: Vue 3 with plain Vite (no Nuxt server directory). btit keeps Nuxt in static mode (`ssr: false`) and does not move stacks in these phases. | Open: Rand to confirm |
| D7 | Desktop and browser at the same time: loopback TCP for both when `ui` is on; a second listener later if needed | Open: Rand to confirm |
| D8 | Who made a change on the web: out of scope here. If needed, the proxy's identity header is passed to `service` in a later PRD. | Open: Rand to confirm |
| D9 | Phase-j's release version is 0.7.0 | Open: Rand to confirm |
| D10 | PRD-UI-12 (byte identity), REQ-RUN-0304 (under 10 Liquid lines in template Rust) and NFR-RUN-0003 cannot all hold once `mcp_app` adds `ServerHandler` methods and desktop hosting passes a shutdown handle into the composition root. Recommended: amend REQ-RUN-0304's cap (about 28 Liquid lines), measured first by phase-j spike j-0c. | Decided: C, `#[cfg(feature)]` (Rand 19 Dec, run-phase-j.7); PRD-UI-12 revised |
| D11 | sc-runtime 0.6.0 is published to crates.io (and tagged) before btit's daemon sprint | Open: Rand to confirm |

## 11. Risks

- **Claude Desktop and local Views.** Support changed several times in autumn 2026. A report dated 2026-12-16 (anthropics/claude-ai-mcp#1435) says a desktop extension renders its View and the same server inside a plugin does not. Prove one View in Claude Desktop before building more.
- **View size.** btit's built JS and CSS are about 1 MB, which becomes one HTML file. The MCP Apps specification states no limit.
- **Large results.** Hosts may not pass very large tool results to a View. List operations used by a View must page.
- **Build cost.** Apps with a UI need Node to build; Linux desktop builds need WebKitGTK.

## 12. Records to amend

| Record | Change |
|---|---|
| sc-runtime PRD section 2, framework charter, requirements out-of-scope list | Make the UI an opt-in capability; keep sessions and authentication out |
| REQ-RUN-0401, REQ-RUN-0303 | The closed answer list grows from five keys to seven |
| REQ-RUN-0301 | Add `ui/` and the desktop crate to the generated layout |
| REQ-RT-0001 | Add the shutdown handle |
| ADR-TRN-0005 | Add the `Host` check; correct its statement that `/mcp` has none (rmcp 3.13 applies one) |
| `mcp-app-layer-prd.md`, ADR-001 | Tools only for the View; direct data plane deferred |
| btit `docs/architecture.md`, `docs/requirements.md` | btit runs on sc-runtime; the Node backend is removed |

The phase-j plan lists further records these decisions touch (its sprint j-1); they are amended, not added.

New requirement records are written only for PRD-UI-01 to PRD-UI-12 (sc-runtime) and PRD-UI-20 to PRD-UI-33 (btit). A review finding that assumes another record "should" exist is not a reason to add one.

## 13. Done when

- A project generated with `ui = web-desktop` and `mcp_app = true` passes the section 9 tests in CI, and its desktop, browser and MCP App each call `widget.create` and show the result.
- btit runs its full feature set in the browser through the daemon, `server/` is gone, its desktop uses the sc-runtime desktop crate, and its MCP App View renders in Claude Desktop.
- No operation exists in more than one place in either repository.

## 14. Evidence

- 2026-12-16 review of both repositories at the baselines above, with tests in a sandbox: the injection (over HTTP against `nuxt dev`, with a stub `bd`), shutdown with an open SSE client, SPA fallback beside `/ops/*`, and `Host` handling. Tauri's custom-protocol single-response limit was read in the tauri 2.10.2 source. Not tested: any Tauri window, or any View inside Claude Desktop.
- Design note: https://claude.ai/artifact/SGjPastGsD99XXH7EhMrSM
- MCP Apps specification 2026-01-26: https://github.com/modelcontextprotocol/ext-apps/blob/main/specification/2026-01-26/apps.mdx
