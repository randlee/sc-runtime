# Requirement: Template example operations `widget.create`, `widget.get`

**Status:** Active  
**Version:** 0.5.0
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** Rand Lee  

---

## REQ-RUN-0302: Template example operations `widget.create`, `widget.get`

**Status:** Active  

### Requirement Statement

Amended 2026-10-25 by [REQ-RUN-0331](../../requirements.md). The widget pair remains the worked example. A layout with a store also has the general database commands in that requirement. Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5): the SQLite store creates the widget table through a `sqlx` migration in its `migrations/` directory (REQ-RUN-0339, REQ-RUN-0308). Amended 2026-12-19 (phase-j, intent A7): each example operation is registered once through the typed `ops.add` function of `sc-command` (REQ-RUN-0346), with no hand-written `routes!` or `#[tool]` wiring.

The worked example is made of two operations named `widget.create` and `widget.get`, each wired through the enabled surfaces as the example wiring table states:

| Piece | Where in the generated project | What it contains |
|---|---|---|
| Types | `crates/api-types` | `pub struct CreateWidget { pub name: String }` and a response struct `Widget`, each deriving `Serialize`, `Deserialize`, `schemars::JsonSchema` and `utoipa::ToSchema`; plus the request struct for `widget.get` |
| Storage | `crates/store-sqlite` | the widget table's `sqlx` migration in `migrations/`, applied when the store opens, and typed functions to insert and to fetch a widget through the `sc-storage` contract (Amended 2026-12-07: phase-h, [ADR-RUN-0023](../ADR-RUN-0023/architecture.md), [ADR-RUN-0026](../ADR-RUN-0026/architecture.md); amended 2026-12-19: REQ-RUN-0339) |
| Service | `crates/service` | `pub async fn create_widget(s: &Stores, input: CreateWidget) -> Result<Widget, sc_error::Error>` and the matching function for `widget.get` (amended 2026-12-27, phase-m, ANC-002: `sc_error::Error` replaces `OpError`) |
| Registration | `crates/daemon` | one `ops.add::<Req, Resp>(name, surfaces, handler)` call of `sc-command` per operation, whose handler calls that operation's service function (REQ-RUN-0346). Amended 2026-12-19 |
| REST | built by the `ops.add` call | `POST /ops/widget.create` and `POST /ops/widget.get`, each with its `utoipa` path, returning `Envelope<Widget>`; no hand-written `routes!` registration. Amended 2026-12-19 |
| MCP | built by the `ops.add` call (only when option `mcp` is `true`) | tools named `widget_create` and `widget_get`, taking `Parameters<...>` of the same `api-types` request structs and returning through `.into_mcp()`; no hand-written `#[tool]` method. The MCP service mode is REQ-RUN-0379. Amended 2026-12-19 |
| CLI | `crates/cli` | one `clap` command per operation; each builds the `api-types` request struct, sends it with `sc_transport::Client::post` (method name illustrative until pinned by [REQ-TRN-0005](../../sc-transport/requirements.md)) to the matching `/ops/...` path, and supports `--json` and the global `--endpoint` option ([REQ-RUN-0310](../../requirements.md)) |
| Test | the generated project's test suite | at least one test that starts a daemon with `sc_runtime::testing::DaemonFixture` and exercises the example through REST, through MCP (when `mcp` is `true`) and through the production CLI command path, composed inside the test process without running the CLI binary. The test runs on a developer's host ([NFR-RUN-0010](../../requirements.md)). This contract does not prescribe the deferred REQ-RUN-0312 helper or test-generation architecture. |

Which derives the struct carries, and that the same struct is the rmcp
`Parameters<T>` input, is conditional on
[ADR-RUN-0203](../../architecture.md) (spike row V2 of
[REQ-RUN-0102](../../requirements.md)). Sprint a-1 made that ADR Active and
proved V2, so these clauses stand. The rule that every surface calls one service
function does not depend on it.

Every handler, tool and command of the example calls the service function and
contains no SQL; REQ-RUN-0201 states this rule in full and owns it (one service
function is the only path to SQL).

The route shape `POST /ops/{name}` is the example's convention only.
Nothing in the `sc-runtime` crate may depend on it.

**MUST statements:**

- The Rust operations of the project rendered from `template/`, other than the script example operations (REQ-RUN-0385), MUST contain exactly one worked example.
- The worked example MUST contain each piece of the example wiring table at the place that table names.

### Rationale

This example is the pattern a project copies for its first real operation and
then deletes. An example that skipped a surface, or reached SQL some other
way, would teach the wrong pattern to every project. The script example operations (REQ-RUN-0385) are ordinary Rust operations, but they
are excluded by name from the one-example count: they show script endpoints, not
the first-operation pattern (phase-l architect ruling R5). Keeping it to one
example keeps the template thin and leaves little to delete. Amended 2026-12-23
(phase-l, ruling R5): the script example operations are excluded by name and added to the `tools/list` check. Where the example
test keeps its database is owned by NFR-RUN-0201 (moved from this record on
2026-12-23, phase-l architect ruling).

### Success Criteria

**Acceptance Criteria:**

- [ ] In a project generated from `wizard/fixtures/sqlite-mcp.json`, `just test` exits 0. Inspect the example test's source: it starts a `DaemonFixture` and calls `widget.create` and `widget.get` through REST, MCP and the CLI. Once the test's name is decided: the `just test` output contains `<name> ... ok`.
- [ ] In a project generated with `mcp` equal to `false`, `just test` exits 0, `crates/daemon/src/mcp.rs` does not exist, and the example test covers REST and the CLI.
- [ ] The generated daemon's `openapi.json` lists the paths `/ops/widget.create` and `/ops/widget.get`. With `mcp` on and the general database surface off, or with no database, an MCP `tools/list` returns exactly `widget_create` and `widget_get`, plus the script example operations (REQ-RUN-0385) when `script_endpoints` is `true`. With `mcp` on and the general surface on, `tools/list` also returns the [REQ-RUN-0331](../../requirements.md) commands, including `delete row`. Amended 2026-10-25.
- [ ] `grep -rn 'ops/' crates/` in the `randlee/sc-runtime` repository (the four library crates) finds no match outside tests and documentation.
- [ ] Inspect the generated project: `crates/daemon` registers `widget.create` and `widget.get` with one `ops.add` call each and contains no `routes!` macro and no `#[tool]` attribute. Amended 2026-12-19.

### Dependencies

**Related:**

- REQ-RUN-0201
- REQ-RUN-0308
- REQ-RUN-0339
- REQ-RUN-0346
- REQ-RUN-0379
- ADR-RUN-0023
- ADR-RUN-0026

### Implementation Notes

Open question: which generated crate or directory hosts the example test, and how
it reaches the `cli` crate's request-construction and rendering functions and
the `daemon` crate's router (library targets in `cli` and `daemon`, or
another arrangement), is not decided. Whichever crate hosts it needs
`sc-runtime` as a dev-dependency; if that crate is `cli`, that is why the CLI
dependency rules count normal dependencies only
([NFR-RUN-0001](../../requirements.md)).

Open question: the name of the example test function is not decided.

Open question: the fields of `Widget`, the name and fields of the `widget.get`
request struct, the name of the `widget.get` service function, the widget
table's columns, and the spelling of the two CLI commands and their
arguments are not stated.

### Related Documents

Split on 2026-12-19: the stateless MCP service and the absent MCP session store moved to REQ-RUN-0379. REQ-RUN-0331, REQ-RUN-0310, REQ-RUN-0312, NFR-RUN-0010 and ADR-RUN-0203 are in `docs/requirements.md` and `docs/architecture.md`.
