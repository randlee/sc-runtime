# Phase-j plan: one core, three presentations

Drafted 17 Dec 2026; revision 2 on 17 Dec 2026 applies hexide-review 1 (`docs/plans/phase-j/reviews/hexide-review-1-summary.json`; disposition in section 10). Plans PRD `docs/plans/phase-j/ui-presentations-prd.md` section 7.1 (PRD-UI-01..12), the sc-runtime half of section 8, section 9 and the sc-runtime rows of section 12. Intent: `docs/plans/phase-j/intent.md`. Status: draft for Rand; no code is written until the intent and section 9 are approved.

Baselines: sc-runtime `develop@0f9a6b26` (workspace 0.6.0; v0.6.0 tagged and on crates.io 18 Dec 2026, D11 done), btit `develop@8dd8499` (read-only), rmcp 3.13.0, axum 0.8.9, tower-http 0.6.11 and tokio-util (both already in the lock, through reqwest and rmcp), cargo-generate 0.25.1, tauri 2.x (btit pins 2.9.5; crates.io has 2.13.1), `@modelcontextprotocol/ext-apps` 2.2.0, `openapi-typescript` 7.13.0, `vite-plugin-singlefile` 2.3.4.

Sprint names: j-3 of revision 1 is merged into j-2 (F3); j-8 is split into j-8a and j-8b (F4). The other names are unchanged so review findings stay traceable.

## 1. Design decisions this plan makes

Departures from a Hexide default are marked.

| # | Decision | Why |
|---|---|---|
| P1 | The Host check, the `/mcp` host list, ending streams on shutdown and UI serving live in `sc-runtime`'s router, configured by `DaemonConfig`. `sc-transport` gains only the public constant `HANDLER_TIMEOUT` and `Client::with_request_timeout` (ruling run-phase-j.245). | The router already owns every middleware layer (`with_request_timeout`, `with_request_tracking`, `with_mcp`). sc-transport binds and connects and "does not know application envelopes" (its lib docs). Config fields are data over code. |
| P2 | PRD-UI-01 is one builder input, `DaemonBuilder::shutdown_on(tokio_util::sync::CancellationToken)`. The existing `on_bound` callback of `run_with_cleanup_and_bound` stays the only report of the bound endpoint. No new public type. `DaemonFixture` uses the same token, and the private `RunControl::shutdown` oneshot is deleted. | F7. A standard token both stops `run()` and is the token rmcp already takes (P3). |
| P3 | Long-lived responses end when shutdown begins by two existing mechanisms: `/mcp` gets `StreamableHttpServerConfig::cancellation_token` set to a child of the daemon's drain token (rmcp derives every session and stream token from it, `tower.rs` lines 1587-2037), and project routes' `text/event-stream` bodies are mapped to `body.into_data_stream().take_until(drain.cancelled_owned())` (futures-util `StreamExt::take_until`, axum `Body::from_stream`). Other bodies keep the existing drain bound (REQ-RT-0005). | F24. rmcp already provides the `/mcp` half; only project routes need the mapping. |
| P4 | The Host allow-list is `DaemonConfig.allowed_hosts: Vec<String>`. **Empty (the default): no router check, and rmcp keeps its loopback default** (0.6.0 behaviour; an empty rmcp list would mean allow-all, `tower.rs` lines 1102-1105). **Non-empty: sc-runtime checks every route on a TCP listener, and `with_mcp` calls `disable_allowed_hosts()` on rmcp's config, so one check decides.** Entries are `host` (any port) or `host:port`, the rule rmcp documents. A rejected request gets a failure envelope, kind `invalid_input`, code `RUNTIME.HOST_REJECTED`. On a UDS listener with a non-empty list, neither check runs (no DNS rebinding on a socket file, ADR-TRN-0005 point 1). | F11, F12. No new `ErrorKind`: sc-command's enum has no 403 kind. |
| P5 | UI files: `DaemonConfig.ui_dir: Option<PathBuf>`, **unconditional, no cargo feature**, served with tower-http `ServeDir::new(dir).fallback(ServeFile::new(dir/index.html))` as the router's fallback. Project routes, `/mcp`, `/health`, `/metrics` and `/openapi.json` match first. `ServeDir` answers non-GET with 405, so an unknown `POST /ops/<op>` never returns `index.html`. A relative `ui_dir` is rejected at startup with `RUNTIME.UI_DIR_RELATIVE`. | F20: dropping the feature is the smaller choice (no cfg'd field, no "set without the feature" error path, no Liquid in the generated `daemon/Cargo.toml`). **Departure (default 11):** every daemon links tower-http's `fs` module; tower-http itself is already in the tree, `fs` adds `mime_guess`, `httpdate`, `http-range-header` and `percent-encoding`. |
| P6 | The composition root resolves a relative `ui_dir` once, against the directory of the config file that set it (sc-config provenance, `Source::file`), and passes an absolute path to sc-runtime. The template's `config/default.json` writes `"ui_dir": "../ui/dist"`. | F21; default 8 (configuration resolved once at the composition root). sc-runtime stays free of sc-config (NFR-RT-0002). |
| P7 | MCP App helpers are a `mcp_app` module in `sc-command` under the existing `server` feature (`#[cfg(feature = "server")] pub mod mcp_app;`). Free functions return rmcp model values; no wrapper type, no macro. | F6; ADR-CMD-0002, ADR-CMD-0003; NFR-RUN-0003. |
| P8 | The desktop crate `sc-runtime-desktop` is a Tauri plugin: one command `call(op, input)`, a `Bridge` that attaches or hosts, and an exit hook. Errors are `sc_command::OpError` (F8). Hosting is a closure the app supplies, so the crate never names the app's assembly. It has no edge to `sc-runtime`. | PRD-UI-07. One error type per surface: the bridge's errors already travel to the UI as envelopes. |
| P9 | Attach or host, with no polling: probe `GET /health` once; on `DAEMON.NOT_RUNNING` call the host closure with a fresh `CancellationToken` and an `on_bound` callback that sends the endpoint on a `tokio::sync::oneshot`. The endpoint arrives: hosted. The sender is dropped (run ended before binding, for example `RUNTIME.LOCK_HELD`): probe once more; reachable means another instance won the race, so attach; otherwise return the host's own `OpError` unchanged (pass-through, ruling run-phase-j.10.22); `DESKTOP.HOST_FAILED` is only for a host that ends `Ok` before binding or misses the deadline. | Default 14: every wait wakes on an event. A daemon that holds the lock but has not bound yet gives the host's own `RUNTIME.LOCK_HELD`; recorded in REQ-DSK-0001 as a known limit. |
| P10 | One application-assembly function, `daemon::start(endpoint_flag, shutdown, on_bound)`, in the generated daemon library. The daemon's `main` and the desktop's host closure both call it; it loads config, resolves `ui_dir` (P6), starts observability and runs `composition::run`. The desktop's `main` gets the endpoint to probe from `daemon::endpoint(endpoint_flag)`. | F1, F2. One wiring of config, logging, stores, routes, MCP and cron for both composition roots. Whether `start` exists in every variant or only with `ui = web-desktop` is decision D10 (Q1). |
| P11 | The npm package `sc-runtime-ui` has no runtime dependencies. The effect each adapter needs is passed in: `httpClient({ baseUrl, fetch })`, `tauriClient(invoke)` (`invoke` from `@tauri-apps/api/core`), `mcpClient(app)` (an ext-apps `App`). A fake client is part of the package. | Default 7; default 17 (the fake is the port's second implementation, used by every app's screen tests). |
| P12 | No adapter throws. Every `call` resolves to an `Envelope`; transport failures become failure envelopes: `CLIENT.UNREACHABLE` (http), `CLIENT.TOOL_ERROR` (mcp result without structured content), and the bridge's `DAEMON.NOT_RUNNING` through `OpError::from_transport_strings`. | PRD section 6: the port returns `Promise<Envelope<O>>` and nothing else. |
| P13 | The TypeScript `Envelope` and `OpError` types are generated, not written: an example binary in sc-command (`crates/sc-command/examples/envelope_openapi.rs`, feature `schema`) prints an OpenAPI document holding the existing `Envelope` and `OpError` schemas; it is committed as `packages/sc-runtime-ui/schema/envelope.openapi.json`, and `openapi-typescript` turns it into `src/generated/envelope.ts`. A sc-command test only compares the committed document with the example's output; it never writes. | F13, F14; default 1. The schemas already exist (`Envelope::<T>::schema()`, `OpError::schema()` under `schema`). |
| P14 | Application TypeScript types come from `openapi.json` through `openapi-typescript` (a standard tool, not a code generator of our own under NFR-RUN-0003). The spec is produced by a daemon test from `routes::openapi_router()`, so no daemon process runs. | D5. |
| P15 | Three entry pages, three composition roots in the generated `ui/`: `index.html` (browser, `httpClient`), `desktop.html` (Tauri window URL, `tauriClient`), `view.html` (single-file View, `mcpClient`). Screens import only `AppClient` and `Host`. | PRD section 5. No `isTauri()` in screens. |
| P16 | The View HTML is embedded in the daemon with `include_str!` from `ui/dist/view.html`. | `mcp-app-layer-prd.md` ADR-001 point 3. In the `mcp_app` variant the UI is built before `cargo build` (Q12). |
| P17 | Template variation: new whole files are selected with `[conditional]` ignores. Existing Rust files vary by `#[cfg(feature)]` (`ui-desktop`, `mcp-app`); ruling run-phase-j.7 C. | PRD-UI-09, PRD-UI-12, REQ-RUN-0303 point 3. |
| P19 | Malformed input still returns an envelope. HTTP: a sc-runtime middleware on the project router turns any 4xx response whose `content-type` is not `application/json` (axum's `JsonRejection` and other extractor rejections are `text/plain`) into a failure envelope, kind `invalid_input`, code `INPUT.INVALID` (constant in sc-command, used by sc-runtime), message = the rejection text. MCP: rmcp's `Parameters<T>` failure is a JSON-RPC `-32602` error; `mcpClient` maps it to the same kind and code. The tauri bridge goes through HTTP and is covered. | btit-plan review F13: PRD section 6 and P12 do not hold for bad input today (`template/crates/daemon/src/routes.rs` uses `Json(body)`; nothing maps `JsonRejection`). Smallest fix: no template change (keeps PRD-UI-12), no wrapper type or custom extractor (NFR-RUN-0003); axum-extra `WithRejection` would need every route edited. Messages differ between adapters for this case; kind and code are the contract. |
| P18 | Parity runs in-process: a Rust test starts `DaemonFixture` on `tcp:127.0.0.1:0` (precedent: `template/crates/daemon/tests/observability.rs`) and runs node on `ui/test/parity.mjs <base-url>`, which calls one list of operations through the http and mcp adapters and prints the envelopes. The node executable and the installed UI are declared inputs: the sc-lint test entry passes `SC_UI_NODE=<path to node>`; the test fails with `PARITY.NODE_MISSING` when the variable is absent or not executable and with `PARITY.UI_NOT_INSTALLED` when `ui/node_modules/sc-runtime-ui` is absent. It never skips. The child's environment is cleared and set to `PATH` built from `SC_UI_NODE`'s directory. | F15; default 19; NFR-RUN-0010 obligation 5 (a fixture daemon on a temporary root may run on a developer's host; node is a client). |

## 2. Crate and package map

### 2.1 Layers

Lower rows are lower layers. No edge runs inside a layer.

| Layer | Crates and packages | Phase-j change |
|---|---|---|
| L5 Composition roots (generated) | `daemon` binary (`daemon/src/main.rs`), `desktop` binary (new, `ui = web-desktop`), `cli` binary; the three `ui/` entry points (`main.ts`, `desktop.ts`, `view.ts`) | j-7, j-8a, j-8b |
| L4 Application assembly (generated) | `daemon` library: `start`, `endpoint`, `composition`, `routes`, `mcp`, `view` (new), `observability`, `cron`; `ui/` screens | j-7, j-8a, j-8b |
| L3 Application core (generated) | `service`, `api-types`, stores | none |
| L2 Framework assembly and shell | `sc-runtime`, `sc-runtime-desktop` (new) | j-2, j-6 |
| L1 Standalone | `sc-config`, `sc-transport`, `sc-command`; npm `sc-runtime-ui` (new; no Rust edges) | j-4, j-5 |

The generated `desktop` and `daemon` binaries are siblings in L5 and do not depend on each other: both depend on the `daemon` library in L4 (F1). `sc-runtime` and `sc-runtime-desktop` are siblings in L2 with no edge between them; the desktop's tests use `sc-runtime`'s test fixture as a dev-dependency only. `sc-runtime-ui`'s contract with the crates is the JSON of PRD section 6, generated from sc-command's schema (P13) and checked by the parity test (P18).

### 2.2 What each changed or new artifact owns

| Artifact | Layer | Owns | Kind | Allowed dependents |
|---|---|---|---|---|
| `sc-runtime` | L2 | `shutdown_on`; Host check; stream ending; `/mcp` host and token settings; UI fallback | composition machinery | generated `daemon` library |
| `sc-command` (`server` feature) | L1 | `mcp_app::{MIME, ViewUri, resource, contents, tool_meta, capabilities}`; example `envelope_openapi` | port types (plain values) | `sc-runtime`, `sc-cron` (unchanged), `sc-runtime-desktop`, generated crates (unchanged, REQ-RUN-0301) |
| `sc-runtime-desktop` | L2 | `Bridge` (attach or host, `call`, `shutdown`); Tauri plugin `sc` with command `call` | driving adapter (Tauri to the daemon's HTTP surface) | generated `desktop` only |
| npm `sc-runtime-ui` | L1 (TypeScript) | `AppClient`, generated `Envelope`/`OpError`, `Host`, `httpClient`, `tauriClient`, `mcpClient`, `fakeClient`, `toolName` | port, three driven adapters, test double | generated `ui/`, btit frontend |
| generated `daemon` library | L4 | `start`, `endpoint`, `view` (new) | application assembly | `daemon` and `desktop` binaries |
| generated `desktop` binary | L5 | Tauri entry point: probe endpoint, build `Bridge`, run Tauri | composition root | none |
| generated `ui/` | L4 (screens), L5 (entry points) | screens, generated types, parity script | screens plus three composition roots | none |

### 2.3 Dependency edges and the symbol that needs each

New or changed edges only.

| From | To | Symbol | Kind |
|---|---|---|---|
| `sc-runtime` | `tokio-util` 0.7 (in the tree through rmcp) | `sync::CancellationToken` in `shutdown_on`, the drain token, rmcp's `cancellation_token` | normal |
| `sc-runtime` | `futures-util` 0.3 (in the tree through axum) | `StreamExt::take_until` in `router::end_streams_on_drain` | normal |
| `sc-runtime` | `tower-http` 0.6, feature `fs` (in the tree through reqwest) | `services::ServeDir`, `services::ServeFile` in `router::with_ui` | normal |
| `sc-runtime` | `rmcp` (existing) | `StreamableHttpServerConfig::{cancellation_token, disable_allowed_hosts}` in `router::with_mcp` | existing edge, new use |
| `sc-runtime` | `sc-command` (existing) | `Envelope::failure`, `OpError::from_code`, `ErrorKind::InvalidInput` for `RUNTIME.HOST_REJECTED` | existing edge, new use |
| `sc-command` | `rmcp` (existing, `server` feature) | `model::{RawResource, Resource, ReadResourceResult, ResourceContents, Meta, ServerCapabilities}` (names checked against `rmcp::model` in j-4) | existing edge, new use |
| `sc-runtime-desktop` | `sc-transport` | `Client::{new, get, post}`, `Endpoint`, `TransportError` | normal |
| `sc-runtime-desktop` | `sc-command` | `Envelope`, `OpError::{from_code, from_transport_strings}`, `ErrorKind` | normal |
| `sc-runtime-desktop` | `tokio-util` | `sync::CancellationToken` (host closure argument; cancelled in `shutdown`) | normal |
| `sc-runtime-desktop` | `tokio`, feature `sync` | `sync::oneshot` (bound report, P9) | normal |
| `sc-runtime-desktop` | `tauri` 2 | `plugin::{Builder, TauriPlugin}`, `command`, `generate_handler!`, `State`, `RunEvent`, `Runtime`, `async_runtime::{spawn, JoinHandle}` | normal |
| `sc-runtime-desktop` | `tauri-plugin` 2 | `Builder::new(&["call"]).build()` in `build.rs` (command permission; confirmed in j-0a) | build |
| `sc-runtime-desktop` | `serde_json` | `Value` | normal |
| `sc-runtime-desktop` (dev) | `sc-runtime` with `test-util`, `hexide-testing`, `tokio` (test), `axum`, `utoipa-axum` | `Daemon::builder`, `shutdown_on`, `run_with_cleanup_and_bound`, `DaemonFixture`, `HANG_GUARD`, test routes | dev |
| generated `desktop` | `daemon` library | `endpoint`, `start` | normal |
| generated `desktop` | `sc-runtime-desktop` | `Bridge::attach_or_host`, `plugin` | normal |
| generated `desktop` | `tauri`, `tauri-build` | `Builder`, `generate_context!`, `tauri_build::build` | normal, build |
| generated `daemon` library | `tokio-util` (existing workspace dependency, made non-optional where `start` exists) | `CancellationToken` in `start` | normal |
| generated `ui/` | `sc-runtime-ui` | the port and adapters | npm |
| generated `ui/` | `vue`, `@tauri-apps/api` (desktop), `@modelcontextprotocol/ext-apps` (View); dev: `vite`, `@vitejs/plugin-vue`, `typescript`, `vitest`, `@vue/test-utils`, `happy-dom`, `openapi-typescript`, `vite-plugin-singlefile`, `@playwright/test` | entry points, build, tests | npm |

The generated `desktop` has no edge to `sc-config`, `sc-transport` or `sc-runtime` (F2): the endpoint type flows through `daemon::endpoint` and `Bridge`, and the token is created inside `Bridge`.

### 2.4 Where each PRD requirement lives

| PRD | Artifact | Module or file | Existing dependency that does the work |
|---|---|---|---|
| PRD-UI-01 | `sc-runtime` | `builder.rs` (`shutdown_on`), `shutdown.rs`, `testing.rs` | tokio-util `CancellationToken` |
| PRD-UI-02 | `sc-runtime` | `router.rs` (`with_mcp`, `end_streams_on_drain`), `builder.rs::serve` | rmcp `cancellation_token`; futures-util `take_until` |
| PRD-UI-03 | `sc-runtime` | `config.rs`, `router.rs` (`with_host_check`) | `axum::http::uri::Authority` |
| PRD-UI-04 | `sc-runtime` | `router.rs::with_mcp` | rmcp `disable_allowed_hosts` |
| PRD-UI-05 | `sc-runtime` | `config.rs`, `router.rs` (`with_ui`) | tower-http `ServeDir`, `ServeFile` |
| PRD-UI-06 | npm `sc-runtime-ui` | `packages/sc-runtime-ui/src/*.ts` | injected `fetch`, Tauri `invoke`, ext-apps `App.callServerTool`; `openapi-typescript` |
| PRD-UI-07 | `sc-runtime-desktop` | `src/bridge.rs`, `src/plugin.rs` | tauri plugin builder, sc-transport `Client` |
| PRD-UI-08 | `sc-command` (helpers), template (`daemon/src/view.rs`, `ui/view.html`) | `src/mcp_app.rs` | rmcp model types; `vite-plugin-singlefile` |
| PRD-UI-09 | template, wizard | `wizard/answers.schema.json`, `template/cargo-generate.toml`, hook | cargo-generate `[conditional]` ignore |
| PRD-UI-10 | template | `daemon/tests/parity.rs`, `daemon/tests/api_snapshots.rs` (j-A), `ui/test/parity.mjs`, `ui/parity.json`, `desktop/tests/bridge_parity.rs` | `openapi-typescript` |
| PRD-UI-11 | template CI | `wizard/fixtures/*.json`, `.github/workflows/template.yml` | the existing one-job-per-fixture matrix |
| PRD-UI-12 | retired | none (run-phase-j.7 C) | |

## 3. Budgets

Production lines as sc-lint counts them. Headroom is about 15% on the phase-j addition only (the phase-h precedent for an existing crate), rounded up to 10. **Before Rand freezes anything, j-1 replaces every "baseline" below with `sc-lint lint line-counts` output at the j-1 commit and compares it with an independent count (code-growth guideline section 4).** Whether `crates/sc-runtime/src/testing.rs` (feature `test-util`, counted by sc-lint today) counts is Q16.

| Crate or package | Baseline (provisional) | Phase-j addition | Budget (provisional) | How the addition was estimated |
|---|---|---|---|---|
| `sc-runtime` | 1,279 (hexide-review 1 independent count, includes `testing.rs`) | +145 (j-2: lifecycle 30, HTTP surface 90, REQ-RT-0014 OpenAPI 25) | baseline + 170 (provisional; j-1, run-phase-j.1.18) | rejection-to-envelope middleware 15 (P19); `shutdown_on` 10; fixture on the token, oneshot removed -5; drain token to rmcp 5; project event-stream mapping 20; Host check and authority match 40; rmcp host disable 5; UI fallback 15; relative `ui_dir` rejection 5; config fields 4; error code use 6. |
| `sc-command` | 815 (review count) | +140 (j-4a: Envelope components 15, Ops 80; j-4: mcp_app 45) | baseline + 160 (provisional; j-1, run-phase-j.1.18) | `ViewUri` with validation 12, `resource` 8, `contents` 8, `tool_meta` 6, `capabilities` 8, `MIME` and glue 3. The `envelope_openapi` example is outside `src/` and not counted. |
| `sc-runtime-desktop` (new) | 0 | +150 | 180 (no op-name check, Q9 ruling) | `Bridge` struct 5; `attach_or_host` 45; `call` 25; `shutdown` 15; plugin and command 35; exit hook 15; module glue 10. `DesktopError` and `Mode` removed (F8, F10). |
| `sc-transport` | 1,024 | 0 | 1,024 (frozen at baseline) | P1. |
| every other workspace crate | sc-lint at j-1 | 0 | frozen at baseline, or the existing phase-h target where one exists | F17: every crate has an entry. |
| npm `sc-runtime-ui`, hand-written `src/*.ts` (non-blank, non-comment; `src/generated/` excluded as generated output) | 0 | +128 | 150 | `-32602` mapping 8 (P19); `AppClient` 5, `Host` 15, `httpClient` 25, `tauriClient` 12, `mcpClient` 25, `fakeClient` 20, `toolName` 3, index and constants 15. `Envelope`/`OpError` are generated (P13). |
| Template additions | | Rust: `daemon/src/view.rs` 35, `desktop/src/main.rs` 30, `daemon::start`/`endpoint` about 40 moved from `main.rs`; TypeScript/Vue: entry points 3 x 12, screens 70, parity script 40 | Q17 | Compared with `template/crates/daemon/src/routes.rs` (164 lines for three routes). |

Budget mechanics (j-1):
- `docs/plans/phase-j/plan.toml` holds one frozen `[[reduce]]` entry per workspace crate (phase-h entries carried forward) and the npm package; the `crate-budgets` lint in `sc-lint.toml` points to it (NFR-RUN-0102: this PR merges before code scored against it).
- `scripts/check_crate_budgets.py` also fails on a workspace crate with no entry (F17). Today it checks only listed crates.
- `sc-runtime-desktop`'s entry (value frozen by Rand at j-1 approval) is added in j-6's PR, together with the crate, because the script fails on an entry with no crate and on a crate with no entry (F18). This adds a first entry; it does not change a budget, so NFR-RUN-0102 is not crossed.
- The npm package is counted by sc-lint if it reads `.ts`; otherwise `check_crate_budgets.py` counts `packages/sc-runtime-ui/src` excluding `src/generated/` (Q15).

## 4. Waves and sprints

### 4.1 Sprint graph

```text
wave 1   j-1 budgets   j-0a Tauri spike   j-0b MCP App spike
         j-4a sc-command Ops::add + Envelope    j-4 sc-command mcp_app
         j-2 sc-runtime lifecycle + HTTP surface    j-5 npm package    j-A template track A
wave 2   j-6 sc-runtime-desktop    j-7 template ui = web    A5 tbls snapshots
wave 3   j-8a template ui = web-desktop    j-8b template mcp_app = true
wave 4   j-9 release 0.7.0

j-1  -> j-2, j-4a, j-4, j-5, j-A
j-4a -> j-2, j-4, j-5, j-A
j-0a -> j-6      j-2 -> j-6, j-7      j-5 -> j-7      j-A -> j-7, A5
j-6 -> j-8a      j-7 -> j-8a, j-8b    j-4 -> j-8b
j-5, j-6, j-8a, j-8b, A5 -> j-9
(j-0b blocks nothing: a differing result becomes a fix bead. Claude Desktop checks are on run-phase-j.11; Rand 19 Dec.)
```

- **Width:** wave 1 starts with j-1, j-0a, j-0b (3); then j-4a; then j-2, j-4, j-5, j-A (4). Wave 2: 3. Wave 3: 2. Wave 4: 1.
- **Critical path:** j-1 -> j-4a -> j-2 -> j-7 -> j-8a -> j-9 (six sprints); j-1 -> j-4a -> j-A -> j-7 -> j-8b -> j-9 has the same length. The beads are authoritative for edges.
- **Edges inside a layer:** none between crates. j-7 -> j-8a and j-7 -> j-8b are inside the generated application: j-7 owns every shared template file (below); j-8a and j-8b own disjoint files and run in parallel.
- **Shared-file owners:** j-7 owns only the headings and steps it creates in these files; j-A and A5 edit their own sections. j-7 owns `wizard/answers.schema.json`, `wizard/wizard.json` and pages, `template/cargo-generate.toml` (all answers, all ignore entries for all three variants' files), the post hook, `template/config/default.json`, `template/ui/package.json` and lock (dependencies of all variants), `template/Justfile`, `template/sc-lint.toml`, `template/.github/workflows/ci.yml` (steps for all three smoke tests, each selected by the files present), `.github/workflows/template.yml`, `scripts/new_project.py`, `tests/unit/generation/*`. j-8a owns `template/crates/desktop/**`, `template/crates/daemon/src/composition.rs`, `template/crates/daemon/src/main.rs`, `template/ui/desktop.html`, `template/ui/src/desktop.ts`, its fixture. j-8b owns `template/crates/daemon/src/view.rs`, `template/crates/daemon/src/lib.rs`, `template/crates/daemon/src/mcp.rs`, `template/ui/view.html`, `template/ui/src/view.ts`, `template/ui/vite.view.config.ts`, its fixture. j-9 owns the combined fixture.
- **btit early use:** j-5 through an npm prerelease or the PRD's one-file interim port (Q22). j-2's fixes reach btit in 0.7.0; btit phase-c stays on published 0.6.0 (PRD section 8, D11).

### 4.2 Sprint table

| Sprint | Deliverable | Layer | Needs | Suggested level |
|---|---|---|---|---|
| j-0a | J0 Tauri attach-or-host spike | scratch | none | h |
| j-0b | J0 MCP App in Claude Desktop spike | scratch | none; blocks nothing | h |
| j-1 | budgets (records already on plan/phase-j) | lint config | none | n |
| j-4a | sc-command `Ops::add`, Envelope components, committed Envelope document | L1 | j-1 | h |
| j-4 | J4 MCP App helpers | L1 | j-1, j-4a | f |
| j-2 | J2 sc-runtime lifecycle and HTTP surface | L2 | j-1, j-4a | h |
| j-5 | J5 npm package | L1 | j-1, j-4a | n |
| j-A | Track A template: api-types, migrations, `Ops::add`, api docs, cli (#432-#437) | L4/L5 | j-1, j-4a | n |
| j-6 | J6 desktop crate | L2 | j-2, j-0a | h |
| j-7 | J7 template `ui = web` | L4/L5 | j-2, j-5, j-A | n |
| A5 | tbls schema snapshots | L4/L5 | j-A | n |
| j-8a | J8a template `ui = web-desktop` | L4/L5 | j-6, j-7 | h |
| j-8b | J8b template `mcp_app = true` | L4/L5 | j-4, j-7 | n |
| j-9 | J9 release 0.7.0 | release | j-5, j-6, j-8a, j-8b, A5 | n |

### 4.3 Sprints

All tests follow Hexide default 19: no real time, no sleeps, no polling; every wait is bounded only by `hexide_testing::HANG_GUARD`. Core tests use `tower::ServiceExt::oneshot` on the assembled router. Adapter tests use the real technology and synchronise on its handshake (a bound endpoint, an SSE first event, a child process's exit). Fixture daemons run on a temporary instance root; tests that start a daemon process are gated as NFR-RUN-0010 obligations 2 and 3 require.

#### j-0a Spike: Tauri attach-or-host in one process

Goal: prove the hosting model before j-6 and j-8a. Throwaway branch `scratch/phase-j-0a`; not merged.

Work: a minimal Tauri 2 app whose `main` probes a daemon, or hosts the template's `widget-app` daemon in-process on `tauri::async_runtime`, with a prototype `shutdown_on(CancellationToken)` patched into a local sc-runtime. One `call` command forwards to `sc_transport::Client::post`.

Questions, recorded in `docs/plans/phase-j/spikes/j-0a.md` (j-0b: `spikes/j-0b.md`):
1. `RunEvent::ExitRequested` -> `api.prevent_exit()`, cancel the token, await the host task, `app_handle.exit(0)`: does the daemon drain and release `daemon.lock` on macOS and Linux?
2. With the hosted daemon's signal listeners installed, does Ctrl-C still close the app (Q13)?
3. Does a plugin command need a permission generated by `tauri-plugin`'s build helper, and what does the app's `capabilities/default.json` need? Is the invoke name `plugin:sc|call`?
4. A second app instance attaches to the first's daemon.
5. CI: Linux packages (`libwebkit2gtk-4.1-dev` and others), build time, `xvfb-run` plus `tauri-driver` with `WebKitWebDriver` on `ubuntu-latest`; does a tauri crate in the sc-runtime workspace break `xwin-check`?

Exit: answers written from Linux CI; go or no-go for P8 and P9. Rand's macOS run is recorded on run-phase-j.11 and blocks nothing (no macOS runner exists). A no-go on in-process hosting is a PRD change (D2) and goes to Rand.

#### j-0b Spike: an MCP App View in Claude Desktop from a `.mcpb`

Goal: prove one View renders in Claude Desktop before j-4 and j-8b (PRD section 11).

Work: from a `sqlite-mcp` generated project, hand-add `read_resource`, `list_resources`, a `get_info` declaring resources and the `io.modelcontextprotocol/ui` extension, and `meta` on `widget_get` (`#[tool(meta = ...)]`, supported by rmcp-macros 3.13). Build a View with Vite and `vite-plugin-singlefile` that calls `widget_create` through ext-apps `App.callServerTool`. Package two `.mcpb` variants, because Claude Desktop extensions run stdio servers and the daemon serves streamable HTTP: (a) a `node` entry running `mcp-remote` against `http://127.0.0.1:<port>/mcp`; (b) the same `ServerHandler` over rmcp's stdio transport (`transport-io`).

Questions: which variant renders (anthropics/claude-ai-mcp#1435); whether `list_resources` and the `resources` capability are required; whether the host passes `structuredContent` to the View; whether a 1 MB single-file View loads; the largest list result that reaches the View.

Exit: both `.mcpb` variants build and start. Rand's Claude Desktop result is recorded on run-phase-j.11; it blocks nothing, and a difference from the spec becomes a fix bead.

#### j-0c (retired)

Retired: PRD-UI-12 byte identity and spike j-0c (Rand, run-phase-j.7 C: `#[cfg(feature)]`, Liquid only in Cargo.toml).

#### j-1 Records and budgets

j-1 budgets: sc-lint baselines, the Q16 exclusions and the `[[reduce]]` entries; every record change in section 6 is already on `plan/phase-j`. The bead `run-phase-j.1.18` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-2 sc-runtime lifecycle and HTTP surface (PRD-UI-01..05)

sc-runtime lifecycle and HTTP surface (PRD-UI-01..05): `shutdown_on`, `on_bound`, streams ending at shutdown, the Host check, UI serving. The bead `run-phase-j.1.1` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-4 sc-command MCP App helpers (PRD-UI-08, helpers)

sc-command MCP App helpers (REQ-CMD-0011): `ViewUri`, the view-resource helpers and the tool meta, under the `server` feature. The bead `run-phase-j.1.3` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-5 npm package `sc-runtime-ui` (PRD-UI-06)

npm package `sc-runtime-ui` (PRD-UI-06): the `AppClient` port, `httpClient`, `tauriClient`, `mcpClient`, the fake and the generated envelope types. The bead `run-phase-j.1.10` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-6 Desktop crate `sc-runtime-desktop` (PRD-UI-07)

desktop crate `sc-runtime-desktop` (PRD-UI-07): `Bridge`, the `call` command and the Tauri plugin. The bead `run-phase-j.1.11` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-7 Template `ui = web` (PRD-UI-05, PRD-UI-09, PRD-UI-10, PRD-UI-11, PRD-UI-12)

template `ui = web` (PRD-UI-05, 09..12): answers, the `ui/` project, `daemon::start`, `endpoint`, exit codes, `ui_dir` resolution, parity and type-drift tests. The bead `run-phase-j.8.3` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-8a Template `ui = web-desktop` (PRD-UI-07, PRD-UI-09, PRD-UI-10, PRD-UI-11)

template `ui = web-desktop` (PRD-UI-07, 09..11): `crates/desktop`, the token and `on_bound` parameters, the bridge parity test. The bead `run-phase-j.9.1` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-8b Template `mcp_app = true` (PRD-UI-08, PRD-UI-09, PRD-UI-10, PRD-UI-11)

template `mcp_app = true` (PRD-UI-08, 09..11): the View, its MCP handler methods, the fixture. The bead `run-phase-j.9.2` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

#### j-9 Release 0.7.0 (D9)

release 0.7.0 (D9): the combined fixture, template pins and release inputs. The bead `run-phase-j.10.1` is the source for goals, tasks, signatures, tests and records; this plan does not restate them.

## 5. Tests against PRD section 9

| PRD section 9 layer | Where | Sprint |
|---|---|---|
| Operations: Rust tests on `service` | existing generated `service` and `cli` tests | unchanged |
| Screens: component tests against a fake `AppClient` | `ui/test/WidgetForm.test.ts` with `fakeClient` | j-5, j-7 |
| Adapters: one list through http and mcp against one test daemon | `daemon/tests/parity.rs` + `ui/test/parity.mjs` + `ui/parity.json` | j-7 |
| Desktop bridge: the same list through the function behind `call`, no window | `desktop/tests/bridge_parity.rs`; generic `sc-runtime-desktop/tests/bridge.rs` | j-6, j-8a |
| Types: regenerate from `openapi.json`, fail on a difference | j-A's `daemon/tests/api_snapshots.rs` + `npm run check:types`; the envelope types by `check:generated` and the sc-command compare test | j-5, j-7 |
| Shells: start, load the first screen, call one operation | `smoke.spec.ts`, `desktop.spec.ts`, `view.spec.ts` (generated CI, NFR-RUN-0010 gated) | j-7, j-8a, j-8b |
| sc-runtime's own fixes | j-2 tests | j-2 |

## 6. Record changes (sprint j-1 unless marked)

### 6.1 New requirement records (only for PRD-UI-01..12)

REQ-RUN-0332 appears in phase-c plans but not in `docs/requirements.md`; it is not reused.

| PRD | New record | File |
|---|---|---|
| PRD-UI-01 | REQ-RT-0009 `shutdown_on(CancellationToken)` stops `run()`; `on_bound` reports the endpoint | `docs/sc-runtime/requirements.md` |
| PRD-UI-02 | REQ-RT-0010 `/mcp` streams (rmcp token) and project event streams end when shutdown begins | same |
| PRD-UI-03 | REQ-RT-0011 `Host` allow-list on TCP from `DaemonConfig.allowed_hosts` | same |
| PRD-UI-04 | REQ-RT-0012 `/mcp` with a configured list: router decides, rmcp's check off; empty list keeps rmcp's loopback default | same |
| PRD-UI-05 | REQ-RT-0013 Built UI below the routes with an SPA fallback; `ui_dir` absolute | same |
| PRD-UI-06 | REQ-UI-0001 One npm package holds the port, the adapters and the fake; envelope types generated from sc-command | `docs/sc-runtime-ui/requirements.md` (new) |
| PRD-UI-07 | REQ-DSK-0001 Desktop crate: attach or host, `call`, shutdown on close | `docs/sc-runtime-desktop/requirements.md` (new) |
| PRD-UI-08 | REQ-CMD-0011 MCP App helpers under the `server` feature | `docs/sc-command/requirements.md` |
| PRD-UI-09 | REQ-RUN-0334 Answers `ui` and `mcp_app` and what each renders | `docs/requirements.md` |
| PRD-UI-10 | REQ-RUN-0335 Generated parity test and type-drift check | same |
| PRD-UI-11 | REQ-RUN-0336 Template CI matrix covers each new answer combination | same |
| PRD-UI-12 | REQ-RUN-0337 Optional parts are gated by `#[cfg(feature)]`; unselected files are removed whole (byte identity retired, run-phase-j.7 C; text per bead `run-phase-j.8.3`) | same |

### 6.2 Amendments listed in PRD section 12

| Record | Change |
|---|---|
| `docs/prd/sc-runtime-prd.md` section 2 | Part 7, "UI presentations (opt-in)", with the PRD as its stated reason (PRD-ENG-7); revision history row. |
| `docs/framework-charter.md` | Generated projects may own a UI; published crates own the shell logic and the client port; sessions and authentication stay out. |
| `docs/requirements.md` out-of-scope table | Sessions and authentication stay "never"; serving a built UI is in scope (REQ-RT-0013). The Host check is in scope (REQ-RT-0011, REQ-RT-0012); bearer token and Origin stay out. "stdio MCP clients": per j-0b (Q10). |
| REQ-RUN-0401 | Options `ui`, `mcp_app`, `port` and the `if`/`then` rule; text per bead `run-phase-j.8.3`. |
| REQ-RUN-0303 | Effect rows for `ui` and `mcp_app`; success criteria for the new fixtures. |
| REQ-RUN-0301 | Layout gains `ui/` and `crates/desktop` (conditional); the daemon library's `start` (per D10). |
| REQ-RT-0001 | Call table gains `.shutdown_on(token)`. |
| ADR-TRN-0005 | Not amended in place. Superseded for the Host check by ADR-RT-0006, ADR-RT-0007 and ADR-RT-0008 (a Host check exists, in sc-runtime, configured by `allowed_hosts`; rmcp 3.13 checks loopback by default) (Q11). |
| `docs/mcp-app-layer-prd.md` ADR-001 | Points 2 and 5 (direct data plane, data-plane token) deferred; Views use tools only (D4). Point 3 kept. |

### 6.3 Amendments the decisions force but PRD section 12 does not list (Q2)

Records committed in j-1: ADR-RT-0006, ADR-RT-0007, ADR-RT-0008; ADR-RUN-0003 and ADR-RUN-0303 0.2.0; REQ-RUN-0005, REQ-RUN-0354, REQ-RUN-0355; NFR-CMD-0003 1.1.0; REQ-CMD-0011; REQ-RUN-0401, REQ-RUN-0402.

| Record | Why it must change |
|---|---|
| NFR-RT-0001 | The builder's public methods are pinned at seven; `shutdown_on` is the eighth. ADR-RT-0003 and NFR-RT-0001 say the rmcp service is "mounted as given"; `with_mcp` now sets its cancellation token and, with a non-empty list, disables its host check. |
| NFR-RT-0003 | Allowed dependencies gain `tokio-util`, `futures-util`, `tower-http` (`fs`). |
| ADR-RT-0003 | As above. |
| NFR-CMD-0001 | `mcp_app` sits under `server`; no new feature. |
| REQ-RUN-0304 | Per D10 (Q1). |
| REQ-RUN-0001, `docs/architecture.md` layer table | New crate, `packages/`, the layers of section 2.1 (application assembly below the composition roots). |
| NFR-RUN-0003 | Chosen crates gain tower-http (file serving) and tauri (desktop shell); a TypeScript row names Vite, Vue and openapi-typescript. |
| NFR-RUN-0102 | Points to `docs/plans/phase-j/plan.toml`; every crate has a frozen entry. |
| REQ-RUN-0203 | "REST, MCP and CLI return the same envelope" gains malformed input: kind `invalid_input`, code `INPUT.INVALID` on HTTP (sc-runtime) and in the MCP adapter (P19); messages may differ. |
| REQ-RUN-0701, REQ-RUN-0702 | Release covers the npm channel and the new crate. |
| `.sc/hexide/` | No new exception. The two departures (P5 default 11; template budgets if Q17 chooses A) are stated in their records, as the departure rule requires. Plan decision: a departure from a Hexide default is stated in the record that makes it. |

## 7. Release

- Version 0.7.0 for every crate and the npm package (D9; the npm script requires package version = tag version).
- Crates: `crates-publish.yml` in `publish_order`; `sc-runtime-desktop` is order 12.
- npm: built once by `release.yml`, published by `npm-publish.yml` (dry run first). Channel `npm` already exists in `release/publish-channel-contracts.toml`; the `npm` environment and `NPM_TOKEN` must exist before the release (owner task).
- Template pins: `sc-* = "0.7.0"`, `sc-runtime-desktop = "0.7.0"`, `"sc-runtime-ui": "0.7.0"`. Until publication, `just new` in checkout mode patches crates (existing) and the npm dependency (j-7).
- A prerelease for btit (Q22) uses `npm_release.py`'s existing rule: a version with `-` publishes under the `next` dist-tag.
- btit phase-d gate: both registries show 0.7.0.

## 8. Risks

| Risk | Effect | Handling |
|---|---|---|
| In-process hosting inside Tauri fails on one platform | P8, P9 do not hold | j-0a first; a no-go goes to Rand as a D2 change |
| Claude Desktop does not render a local View, or needs stdio | PRD section 13 MCP App bullet; btit PRD-UI-32 | j-0b first; two packagings tried (Q10) |
| D10: byte identity, the Liquid cap and the no-macro rule conflict | PRD-UI-12 or REQ-RUN-0304 must give | decided: run-phase-j.7 C (byte identity retired) |
| Tauri in the workspace needs WebKitGTK in Linux CI and may break `xwin-check` | CI cost and breakage | j-0a measures; existing action; exclusion with a reason if needed |
| View size (btit's bundle about 1 MB) and large tool results | The View may not load or may not get data | j-0b measures; View list operations page |
| Node required to build any app with a UI; `include_str!` ties the daemon build to the UI build in `mcp_app` | Rust-only flows break for that variant | `ui-build` runs first in the generated lint and test profiles (Q12) |
| Smoke tests start a daemon process | NFR-RUN-0010 | Generated CI only, behind the three environment checks |
| A daemon holding the lock but not yet bound when the desktop starts | the host's `RUNTIME.LOCK_HELD` | Recorded limit (P9) |
| `openapi-typescript` output for the generic envelope | `Envelope<T>` not generic | j-5 fallback alias over generated shapes |
| (closed) 0.6.0 published 19 Dec 2026 | btit phase-c | D11 done |

## 9. Questions for the owner

Each has the assumption or recommendation the plan is written on.

| # | Question | Assumption or recommendation |
|---|---|---|
| Q1 (D10, F23) | PRD-UI-12, REQ-RUN-0304 and NFR-RUN-0003 cannot all hold once `mcp_app` adds `ServerHandler` methods and desktop hosting passes a token and `on_bound` through `daemon::start`. **A:** Liquid on existing lines, REQ-RUN-0304's locations and cap amended. **B:** whole-file variants of `lib.rs`, `mcp.rs`, `composition.rs`, `main.rs` chosen by the post hook (no Liquid; duplicated lines). **C:** `#[cfg(feature)]` in Rust as for `cron`/`general-db`, `daemon::start` unconditional, PRD-UI-12 relaxed for the files that change. | **Not assumed.** j-0c measures all three with P2, P5, P7 and P10 applied and presents the numbers; D10 is decided before j-7. |
| Q2 | PRD section 12 omits records the decisions force (section 6.3). | **Assumed** amended in j-1 as consequences of PRD-UI-01..12; no new ids. |
| Q3 (D11) | 0.6.0 publication. | **Done:** v0.6.0 tagged and published 19 Dec 2026 (Rand confirmed). |
| Q4 | D5. | **Assumed confirmed**; `openapi-typescript` is a standard tool. |
| Q5 | D6. | **Assumed confirmed**; the npm package has no Vue dependency. |
| Q6 | D7: one fixed loopback port collides across 10 to 20 apps. | **Ruled** (section 9.1): no default port; a wizard `port` answer checked against `docs/port-map.md`. |
| Q7 | D8. | **Assumed confirmed** (out of scope). |
| Q8 | D9. | **Decided** 0.7.0, npm in lockstep (Rand 19 Dec). |
| Q9 (F9) | How `op` becomes the request path. **Drop the check:** `op` is put in the path as is (saves about 10 lines; a crafted `op` such as `../health` can reach another route of the same daemon, which the UI can already call). **Percent-encode `op` as one path segment:** no validation code, no traversal, and dotted names stay unchanged. | **Recommend percent-encoding** (smallest change that keeps `op` inside `/ops/`). |
| Q10 | Claude Desktop extensions run stdio servers; the daemon serves streamable HTTP; stdio clients are out of scope today. | **Informed by j-0b (non-blocking)**; default `mcp-remote` (no new code). |
| Q11 | ADR-TRN-0005 point 4 asks for a later ADR; PRD section 12 says amend. | **Decided:** the superseding route: ADR-RT-0006, ADR-RT-0007 and ADR-RT-0008; ADR-TRN-0005 is not amended in place. |
| Q12 | `include_str!` ties the daemon build to the UI build in `mcp_app`. | **Assumed** yes; `ui-build` runs first. |
| Q13 | A hosted daemon keeps its signal listeners. | **Assumed** yes; j-0a confirms. |
| Q14 | Host list semantics (P4). | **Assumed** as P4. |
| Q15 | Counter for the npm package's budget. | **Assumed** sc-lint if it reads `.ts`, otherwise `check_crate_budgets.py`, `src/generated/` excluded. |
| Q16 (F16) | `crates/sc-runtime/src/testing.rs` (behind `test-util`, used only by tests) is counted by sc-lint today, so the review's count (1,279) is above revision 1's budget (1,260). **Count it:** budgets as in section 3 (1,410). **Exclude it** in `[line_counts.exclusions]` as test-only, like `crates/sc-storage/src/conformance.rs`: baseline drops by its production lines and the budget with it. | **Recommend excluding** (it is compiled only through a test feature, the precedent already in `sc-lint.toml`). Either way j-1 baselines from sc-lint before Rand freezes. |
| Q17 (F19) | Template code has no budget. **A:** a stated departure: template code is reported at each wave close, not budgeted. **B:** budget a rendered fixture (for example `sqlite-ui-desktop-mcp-app`) counted by sc-lint after generation in the template matrix. | **Recommend B** for the combined fixture only; it is the one that holds all phase-j template code. |
| Q22 (F22) | btit before 0.7.0. **Prerelease:** publish `sc-runtime-ui@0.7.0-alpha.N` under `next` from the integration trunk after j-5 lands. **Interim port:** btit keeps the port in one file that phase-d deletes (PRD section 8). | **Recommend the prerelease** (btit then never copies adapter logic). j-1 checks whether an alpha tag also publishes crates through `release.yml`, and how to keep it npm-only if not. Plan and intent both say this. |

### 9.1 Rand's rulings, 18 Dec 2026

These replace the assumptions above where they differ.

| # | Ruling (Rand's words) | Effect on the plan |
|---|---|---|
| Q6 | "every app needs a different port we do not want to set a default port. we should consider defining a port map of ports already used." | No default port in the template. A port map of ports already in use is designed in j-1, and generation picks a port that is not in it. Open design point: where the map lives (committed in sc-runtime, machine-local, or both). |
| Q9 | "isn't this part of how ui clients are built?" | Not a separate decision. `httpClient` percent-encodes `op` as one path segment when it builds the URL (j-5). |
| Q16 | "sc-lint skips tests (make sure you understand the attributes)"; "exclude tests from line counts" | sc-lint already skips `#[test]` and `#[cfg(test)]` code. Test-support code compiled only through a test feature (`#[cfg(feature = "test-util")]`) is counted today, so j-1 excludes it in `[line_counts.exclusions]`: `crates/sc-runtime/src/testing.rs` and `crates/sc-command/src/observability/test_util.rs`, plus any other test-feature-only file j-1 finds, following the existing `test_util.rs` and `conformance.rs` precedent. Budgets are baselined after the exclusion. |
| Q17 | "budget for generated app? you can calculate the budget w/ sc-lint after you generate" | The generated fixture is rendered and counted with sc-lint, and its budget is set from that measurement (j-1 for 0.6.0 output; each template sprint reports its count). |
| Q22 | "it likely wont" (btit will not need the package before 0.7.0) | No npm prerelease and no interim port. btit uses `sc-runtime-ui` from 0.7.0. |

## 10. Review disposition (hexide-review 1)

| Finding | Disposition | Where |
|---|---|---|
| F1 | Applied | Section 2.1: application assembly (L4) below the composition roots (L5). |
| F2 | Applied | P10, j-7: `daemon::start` and `daemon::endpoint`; desktop's sc-config and sc-transport edges deleted. |
| F3 | Applied | j-3 merged into j-2; width and critical path restated (4.1). |
| F4 | Applied | j-8 split into j-8a and j-8b; one owner per shared file (4.1). |
| F5 | Applied | j-0b -> j-5 edge removed. |
| F6 | Applied | P7: `mcp_app` under `server`. |
| F7 | Applied | P2: `shutdown_on(CancellationToken)`; `on_bound` is the only bound report; `DaemonHandle` deleted. |
| F8 | Applied | P8, j-6: `OpError` only; `DesktopError` deleted. |
| F9 | Owner question | Q9; recommend percent-encoding. |
| F10 | Applied | j-6: `Mode` and `mode()` deleted. |
| F11 | Applied | P4; j-2 test 8 checks an empty list keeps rmcp's loopback check. |
| F12 | Applied | P4: non-empty list disables rmcp's check; sc-runtime decides. |
| F13 | Applied | P13: `envelope.ts` generated from sc-command's schema with openapi-typescript. |
| F14 | Applied | P13: the example writes; the test only compares. |
| F15 | Applied | P18: `SC_UI_NODE` and the installed UI are declared inputs; named failures; no skip. |
| F16 | Owner question | Q16; j-1 baselines from sc-lint before freezing. |
| F17 | Applied | Section 3: every crate has an entry; the script fails on a crate without one. |
| F18 | Applied | j-6 adds the crate's budget entry in its PR. |
| F19 | Owner question | Q17; recommend budgeting the combined rendered fixture. |
| F20 | Applied | P5: feature dropped, `ui_dir` unconditional (smaller than an error path); default 11 departure stated. |
| F21 | Applied | P6: resolved once against the config file's directory in `daemon::start`; sc-runtime rejects a relative path. |
| F22 | Owner question | Q22; recommend the npm prerelease; intent agrees. |
| F23 | Decided | Q1 (D10): ruling run-phase-j.7 C. |
| F24 | Applied | P3: rmcp's token cancelled on drain; `take_until` for project routes only; rationale corrected. |

| btit review F13 | Applied | P19: sc-runtime maps non-JSON 4xx on project routes to `INPUT.INVALID` envelopes (j-2); `mcpClient` maps JSON-RPC `-32602` the same way (j-5); malformed case added to the parity list (j-7); REQ-RUN-0203 amended. No new edge. |

No finding was rejected.
