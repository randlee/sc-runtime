# Intent - sc-runtime phase-j (one core, three presentations)

Drafted 17 Dec 2026 from the PRD `docs/plans/phase-j/ui-presentations-prd.md` (status Proposed); revision 2 the same day applies hexide-review 1 (`reviews/hexide-review-1-summary.json`). Not yet approved by Rand. The detailed plan is `docs/plans/phase-j/plan.md`.

## What this phase is for

Every sc-runtime app already serves each operation on the CLI, `POST /ops/<op>` and `/mcp` from one `service` function (REQ-RUN-0201). Phase-j adds the missing surface, a UI, without adding a backend. The UI is written once against one client port and runs in three presentations: a Tauri desktop window, a browser served by the daemon, and an MCP App View in a chat host.

sc-runtime builds the reusable parts: runtime fixes, UI file serving, one TypeScript package, one desktop crate, MCP App helpers, and two wizard answers. btit is the first consumer. It moves onto sc-runtime in parallel (btit phase-c, on published 0.6.0, PRD D11) and finishes on the phase-j release (btit phase-d).

The line budgets are the expected optimal size of each design. A crate over budget has the wrong design, and the fix is to redesign it, not to raise the limit.

## Goal

1. **The daemon stops cleanly from code.** `DaemonBuilder::shutdown_on(CancellationToken)` stops `run()`; the existing `on_bound` callback reports where it bound. An open `/mcp` stream or project SSE client no longer holds shutdown for 31 s.
2. **One origin for browser use.** The daemon serves the built UI with an SPA fallback below the project's routes, and checks the `Host` header against a configured allow-list on TCP, deciding for `/mcp` too.
3. **One client port, three adapters.** One published npm package holds `AppClient`, the generated `Envelope`, `Host`, the http, tauri and mcp adapters, and the fake client screens are tested against.
4. **A desktop shell with no logic of its own.** One crate attaches to a running daemon or hosts one in-process through the app's one assembly function, exposes the single `call` command, and stops the hosted daemon on window close.
5. **MCP App helpers in one place.** The `ui://` resource, its MIME type and the tool `_meta.ui.resourceUri` are plain rmcp values in sc-command, under its existing `server` feature.
6. **Scaffolded and tested once.** Two answers, `ui` and `mcp_app`, include whole files. A generated project tests operations once in Rust, screens once against the fake client, and each presentation with one parity check and one smoke test. How `ui = none`, `mcp_app = false` keeps the 0.6.0 bytes is PRD decision D10, measured first.

## Deliverables

| # | Deliverable | Records | Done when |
|---|---|---|---|
| J0 | **Spikes:** Tauri attach-or-host in one process; an MCP App View in Claude Desktop from a `.mcpb`; template options A-C for D10, measured. Throwaway code. | PRD section 11, D10 | Each spike has a written result in `docs/plans/phase-j/spikes.md`; D10 is decided before J7 starts. |
| J1 | **Records and budgets:** new REQ records for PRD-UI-01..12, the section 12 amendments, the forced amendments of plan section 6.3, and one frozen budget per crate in `plan.toml`, baselined from sc-lint. | PRD-UI-01..12; plan section 6 | judge-jev reports no conflict; Rand freezes the budgets; this PR merges before code scored against them. |
| J2 | **sc-runtime lifecycle and HTTP surface:** `shutdown_on`; rmcp's token cancelled on drain and project event streams ended; `Host` allow-list (empty keeps rmcp's loopback default, non-empty decided by sc-runtime alone); `ui_dir` served by tower-http.; malformed input on project routes returned as an `INPUT.INVALID` envelope. One sprint. | PRD-UI-01..05 (REQ-RT-0009..0013) | A daemon with an open `/mcp` stream or project SSE client returns `Ok(())` after the token is cancelled; router tests cover rejected and accepted hosts and the fallback's priority. |
| J4 | **MCP App helpers** in sc-command under `server`. | PRD-UI-08 (REQ-CMD-0011) | The resource, contents and tool meta serialize to the MCP Apps specification 2026-01-26 shapes. |
| J5 | **npm package** `sc-runtime-ui`: port, generated envelope types, three adapters, fake. | PRD-UI-06 (REQ-UI-0001) | `npm ci`, `check:generated`, `build` and tests pass; `npm pack` produces the release archive. |
| J6 | **Desktop crate** `sc-runtime-desktop`: attach or host, `call`, shutdown on close; errors as `OpError`. | PRD-UI-07 (REQ-DSK-0001) | The function behind `call` returns the same envelope as `POST /ops/<op>` in attached and hosted mode, with no window. |
| J7 | **Template `ui = web`** and every shared template file: answers, `ui/`, browser serving, parity test, type-drift check, identity test, fixture. | PRD-UI-09..12 (REQ-RUN-0334..0337) | The `ui = web` fixture passes; every 0.6.0 fixture generates byte-identical output. |
| J8a | **Template `ui = web-desktop`:** `crates/desktop`, `daemon::start` called by both mains, desktop bridge parity, fixture. | PRD-UI-07, 09, 10, 11 | The desktop fixture passes. |
| J8b | **Template `mcp_app = true`:** the View, its handler methods, fixture in btit's shape. | PRD-UI-08, 09, 10, 11 | The View fixture passes and the View renders in Claude Desktop (Rand's check). |
| J9 | **Release 0.7.0:** combined fixture, crates, the new crate and the npm package through the sc-publish kit; template pins. | REQ-RUN-0701, REQ-RUN-0702 | The combined fixture's desktop, browser and MCP App each call `widget.create` and show the result; `sc-runtime-ui@0.7.0` is on npm and every crate is on crates.io at 0.7.0. |

J3 of revision 1 is merged into J2 (review F3).

**Order:** J0 and J1 first, side by side. Then J2, J4 and J5 in parallel. Then J6 (needs J2) and J7 (needs J2 and J5). Then J8a (needs J6, J7) and J8b (needs J4, J7) in parallel. Then J9.

**btit before 0.7.0** (plan Q22, recommended, Rand to confirm): `sc-runtime-ui@0.7.0-alpha.N` is published under the npm `next` tag from the integration trunk after J5 lands, so btit uses the real adapters and never copies one. The alternative is the PRD section 8 one-file interim port.

## Track A: documented API and schema out of the box

Added 18 Dec 2026 by Rand: "plan both in phase-j. you don't need to do a before b, you can start a and b in the first wave." Track A runs alongside the UI track (J0-J9). It has no ordering edge to it, and both start in wave 1.

Purpose, in Rand's words: doc-lead@docli was asked "to create web pages for schema + openapi which I would like integrated into sc-runtime generated scaffolding so our customers get documented api/schema out of the box." While doing that, doc-lead found inconsistencies in the current design (issues #432-#437), and Rand asked for them to be documented "to tighten the product."

| # | Deliverable | Source | Done when |
|---|---|---|---|
| A1 | The generated OpenAPI spec matches the wire: `Envelope` declared, error responses declared, cron routes typed | #435 | The spec validates, and a test compares a real response from each route against its declared schema. |
| A2 | One schema mechanism: SQLite on sqlx migrations, the same as Postgres and MySQL. `schema/membership.toml` is checked against the schema that `tbls` reads from each migrated engine (Rand 18 Dec: tbls, not our own introspection code; it also works on Rand's existing SQLite databases in other projects) | #437 | Every engine's fixture migrates from `migrations/`, and the membership check fails on a planted mismatch. |
| A3 | One source for operation names across HTTP, MCP and CLI (constants in `api-types`) | #433 | Each surface reads its name from the constant, and a renamed constant changes all three. |
| A4 | Committed OpenAPI and MCP tool-list snapshots with a drift test. This is shared with track B's `openapi_drift.rs` (j-7): one test, owned by A4 | #436 | Changing a route or a tool without updating its snapshot fails the test. |
| A5 | The generated project builds and ships its documentation site with a pinned `docli generate`. docli reads committed files only: `api/openapi.json`, `api/mcp-tools.json`, per-database folders `schema/<database>/` holding one `<engine>.tbls.json` per engine that database runs on, its `.tbls.yml` descriptions and its `membership.toml`. The folder groups the engines of one logical database, so docli correlates them and shows which tables and columns each engine has. Files are named per database, not per engine, so an app with several SQLite databases has one folder each (Rand 18 Dec). `membership.toml` remains a runtime input of the schema crate, checked against the tbls files, and `schema/membership.toml`. The template gains a `just docs` recipe writing `site/`, a CI drift check (the committed site must equal a regeneration), an optional Pages workflow, and doc comments on every `api-types` struct and field, `#[utoipa::path]` summary and `#[tool(description)]` | doc-lead 18 Dec (01MA65TS) | Every surface-changing variant (db none/sqlite/postgres/sqlite-postgres, mcp on/off, cron on/off) generates a site that passes `docli --strict-links` with no empty descriptions. |
| A6 | The CLI reuses the `api-types` request structs through `clap::Args`, behind a `cli` feature. Each struct is the single source of truth for its fields across HTTP, MCP, CLI and the docs. A field that isn't shared is blocked with the libraries' own attributes (`#[arg(skip)]`, `#[serde(skip)]`, `#[schemars(skip)]`). Rand 18 Dec: "a6 produces a ssot and reduces chance of user error. as long as you can block items that aren't shared, it thing this is a big improvement." | #434 | The generated CLI declares no request field by hand, and a skipped field is absent from that surface's schema and help. |
| A7 | A typed op-registration function in sc-command, under its `server` feature: `ops.add::<Req, Resp>(name, surfaces, handler)` builds the axum route, the utoipa path, the rmcp tool and the clap command from one line, through each library's builders. Mismatched types or a handler with the wrong signature are build errors (Rand 18 Dec: "I would prefer build errors"; option 1, the typed function). `Surfaces` blocks an operation from a surface. Names come from A3. Amends NFR-RUN-0003 and D5 in J1. | #432 | The template registers every operation through `ops.add` with no hand-written `#[tool]` or route. A compile-fail test shows a request/handler type mismatch fails the build. |

A5 is cross-repo. docli's Phase F (not started) builds the OpenAPI, MCP and schema readers against the snapshots this track commits, so the A5 sprint lands after the docli release it pins.

Dependencies, from doc-lead:
- Hard: A4 provides docli's inputs. A2 is needed because today's `membership.toml` lists `local_notes`, `widgets.host_id` and `remote_audit`, and no DDL creates them.
- Hard for correctness: A1, or every scaffolded project documents the wrong response shape.
- Exact cross-linking: A3. Without it docli matches names heuristically.
- Not a dependency for the docs: A6 and A7. Both are product tightening Rand chose for phase-j.

Order inside the track: A1, A4, A3 and A7 start in wave 1, and A2 and A6 can join them. A7 lands before track B's template sprints (j-7, j-8a, j-8b), because both rewrite the same template files. A5 follows docli's release.

## Out of scope

Each item below needs Rand to open it before any work starts.
- Sessions, user accounts or authentication in the daemon. A proxy signs users in (PRD section 4).
- An `#[operation]` attribute, any macro, a runtime operation table, or a code generator of our own. The one exception is A7's typed `ops.add` function, with NFR-RUN-0003 and D5 amended for it in J1. TypeScript types come from `openapi.json` and sc-command's schema through `openapi-typescript`.
- A direct data plane from a View (`mcp-app-layer-prd.md` ADR-001 points 2 and 5 deferred, D4).
- claude.ai and ChatGPT as hosts; a public HTTPS `/mcp`.
- A mobile desktop build, a second listener (D7), and passing the proxy's identity to `service` (D8).
- Changes to storage, cron, invoke or Monty.
- **No new records** beyond REQ records for PRD-UI-01..12 and the amendments in plan section 6. A review finding that assumes a requirement "should" exist is not a reason to add one.

## How the phase runs

1. Records are in the repo (J1) before code, checked by judge-jev. Rand approves this intent, decisions D5 to D11 and the plan's owner questions first.
2. j-1 baselines every crate from `sc-lint lint line-counts`; Rand freezes one budget per crate in `docs/plans/phase-j/plan.toml` before code.
3. The phase runs on the /hexide-bd-lite process, in waves (plan section 4).
4. Every wave is frozen at its end and gets hexide-review on every crate and package it touched, plus quality-mgr, at `--aggressive`. The `reduce` input is sc-runtime, sc-command, sc-runtime-desktop and the npm package with their phase-j budgets.
5. hexide-bd-architect triages every finding against this intent and stops work the intent does not need. Triaged findings become the next wave. Dev work does not wait for review or triage.
6. Loops only remove complexity. A review, fix, triage or redesign round must not add net production lines, public items or dependencies; a finding that would is rejected at triage or goes to Rand.
7. A gap btit finds in sc-runtime is filed as an sc-runtime issue and planned here, not patched in btit (PRD section 8).
8. A crate over budget is redesigned toward the general solution. A limit raise goes to Rand with its value and the options considered.

## Anchors

To be captured from Rand's approval of this document.
