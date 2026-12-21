# Anchors - phase-j

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-j/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | retired |  | 2026-12-18 |
| ANC-002 | locked |  | 2026-12-18 |
| ANC-003 | locked |  | 2026-12-18 |
| ANC-004 | retired |  | 2026-12-18 |
| ANC-005 | locked |  | 2026-12-18 |
| ANC-006 | locked |  | 2026-12-18 |
| ANC-007 | locked |  | 2026-12-18 |
| ANC-008 | locked |  | 2026-12-18 |
| ANC-009 | retired |  | 2026-12-18 |
| ANC-010 | retired |  | 2026-12-18 |
| ANC-011 | retired |  | 2026-12-18 |
| ANC-012 | retired |  | 2026-12-18 |
| ANC-013 | locked |  | 2026-12-17 |
| ANC-014 | locked |  | 2026-12-17 |
| ANC-015 | locked |  | 2026-12-17 |
| ANC-016 | locked |  | 2026-12-17 |
| ANC-017 | locked |  | 2026-12-17 |
| ANC-018 | locked |  | 2026-12-17 |
| ANC-019 | locked |  | 2026-12-17 |
| ANC-020 | retired |  | 2026-12-17 |
| ANC-021 | locked |  | 2026-12-18 |
| ANC-022 | locked |  | 2026-12-19 |
| ANC-023 | locked |  | 2026-12-18 |
| ANC-024 | locked |  | 2026-12-18 |
| ANC-025 | locked | split from ANC-002 | 2026-12-19 |
| ANC-026 | locked | split from ANC-003 | 2026-12-19 |
| ANC-027 | locked | split from ANC-003 | 2026-12-19 |
| ANC-028 | locked | split from ANC-003 | 2026-12-19 |
| ANC-029 | locked | split from ANC-003 | 2026-12-19 |
| ANC-030 | locked | split from ANC-006 | 2026-12-19 |
| ANC-031 | locked | split from ANC-007 | 2026-12-19 |
| ANC-032 | locked | split from ANC-017 | 2026-12-19 |
| ANC-033 | locked | split from ANC-022 | 2026-12-19 |

## ANC-001

Anchor: Phase-j delivers two tracks, A (documented API and schema) and B (UI presentations), and both start in wave 1 with no ordering between them.

> plan both in phase-j. you don't need to do a before b, you can start a and b in the first wave.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: phase-j waves

## ANC-002

Anchor: A generated sc-runtime project must commit its OpenAPI spec and its MCP tool list as files.

> create web pages for schema + openapi which I would like integrated into sc-runtime generated scaffolding so our customers get documented api/schema out of the box. / 002 don't worry about docli. you are writing tbls/openapi <-- enough information

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 4.

Scope: track A, template

## ANC-003

Anchor: The OpenAPI spec of a generated project must declare the Envelope response shape the daemon sends, including the error envelope.

> I ask he document them to tighten the product.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 4.

Scope: track A

## ANC-004

Anchor: Track B delivers the UI presentations PRD as planned, including refactoring beads-task-issue-tracker (btit) to run on sc-runtime.

> yes, this is a complete plan including integration into beads-task-issue-tracker (which would be refactored to run on sc-runtime.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: track B

## ANC-005

Anchor: Database schema snapshots in a generated project must be produced by tbls.

> since I have a bunch of sqlite db already in other projects, tbls would be easier than using your code

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 3.

Scope: track A, A2/A5

## ANC-006

Anchor: Each database of a generated project must have its own folder, schema/<database>/, named after the database's configured store.

> I don't know about using 'sqlite' as the name. what if an app has 2-3 sqlite bd? / so it docli would know sqlite+postgres were the same data and could coorlate the schema

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 4.

Scope: track A, schema/ layout

## ANC-007

Anchor: Each api-types request struct must be the only declaration of its fields for HTTP, MCP and CLI.

> a6 produces a ssot and reduces chance of user error. as long as you can block items that aren't shared, it thing this is a big improvement.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 3.

Scope: track A, A6

## ANC-008

Anchor: A mismatch between an operation's request type, response type and handler must fail the build.

> I would prefer build errors.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 3.

Scope: track A, A7

## ANC-009

Anchor: Generated apps have no default port; each app gets a port no other app uses, chosen against a map of ports already in use.

> every app needs a different port we do not want to set a default port. we should consider defining a port map of ports already used.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: track B, Q6

## ANC-010

Anchor: Test code, including test-support code compiled only through a test feature, is excluded from line counts and budgets.

> exclude tests from line counts

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: budgets, Q16

## ANC-011

Anchor: The generated app's budget is set from an sc-lint count of the generated output.

> budget for generated app? you can calculate the budget w/ sc-lint after you generate

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: budgets, Q17

## ANC-012

Anchor: No npm prerelease or interim client port is built for btit before 0.7.0.

> it likely wont

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: retired. Version 1.

Scope: track B, Q22

## ANC-013 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: The generated web UI must run unchanged as a Tauri desktop window, a browser page and an MCP App.

> An sc-runtime app's operations are written and tested once, in `service` and `api-types`. The same web UI then runs in three presentations: ... The presentations do not have to run together. Each one is optional per app.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§1 Summary), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 4.

Scope: track B

## ANC-014 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: No presentation in a generated project may add a backend; every presentation must call the operations in `service`.

> G1 One core. Operations exist once, in `service`, with their types in `api-types`. No presentation adds an operation or a backend of its own.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§3 G1), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 4.

Scope: track B

## ANC-015 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: Generated screens must call operations only through `AppClient.call`.

> G2 One UI. Screens are written once and depend on one client port. The code that differs per presentation is one adapter and one shell.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§3 G2, §6 Client port), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 3.

Scope: track B

## ANC-016 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: Each presentation must be selected by a wizard answer that includes or excludes whole files.

> G3 Scaffolded. A new app gets the UI and any of the three presentations from wizard answers, with whole-file include or exclude (REQ-RUN-0303).

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§3 G3), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 3.

Scope: track B

## ANC-017 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: Operation behaviour in a generated project must be tested once, in Rust.

> G4 Tested once. Operation behaviour is tested in Rust once. Screens are tested once against a fake client. Each presentation adds only a parity check and a smoke test.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§3 G4), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 3.

Scope: track B

## ANC-018 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: Every presentation in a generated project must return the sc-command Envelope unchanged.

> Result | The sc-command `Envelope`: {"version","ok","data","error"}. Every presentation returns it unchanged. / Desktop bridge | One Tauri command, `call(op, input)`

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§6 shared contract), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 4.

Scope: track B

## ANC-019 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: TypeScript input and output types are generated from the daemon's `openapi.json`, never written by hand.

> Types | TypeScript input and output types are generated from the daemon's `openapi.json`, never written by hand

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§6 Types), authored 17 Dec 2026, 2026-12-17. Status: locked. Version 3.

Scope: generated project ui/ and the sc-runtime-ui npm package

## ANC-020 (docs/plans/phase-j/ui-presentations-prd.md)

Anchor: A generated project with `ui = none` and `mcp_app = false` is byte-identical to one generated by 0.6.0 with the same answers.

> A generated project with `ui` = `none` and `mcp_app` = `false` is byte-identical to one generated by 0.6.0 with the same answers.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§7.1 PRD-UI-12), authored 17 Dec 2026, 2026-12-17. Status: retired. Version 1.

Scope: track B

## ANC-021

Anchor: Scaffolding must expose every operation on HTTP, MCP and the CLI/UI by default.

> all of the anchors extablish parity between all 3 output channels. Parity is the devault/generated case, any interface can opt/out add customized calls post scaffolding.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 4.

Scope: both tracks

## ANC-022

Anchor: The wizard must allow a project to be generated without the HTTP UI.

> anc-022 http-ui/mcp-app are optional

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 4.

Scope: track B, scaffolding

## ANC-023

Anchor: A generated project must allow an operation to be removed from one interface without changing the other interfaces.

> all of the anchors extablish parity between all 3 output channels. Parity is the devault/generated case, any interface can opt/out add customized calls post scaffolding.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 3.

Scope: both tracks

## ANC-024

Anchor: A generated project must allow a custom call to be added to one interface without adding it to the other interfaces.

> all of the anchors extablish parity between all 3 output channels. Parity is the devault/generated case, any interface can opt/out add customized calls post scaffolding.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-18. Status: locked. Version 3.

Scope: both tracks

## ANC-025

Anchor: CI in a generated project must fail when a committed OpenAPI, MCP tool-list or tbls snapshot differs from a fresh regeneration.

> create web pages for schema + openapi which I would like integrated into sc-runtime generated scaffolding so our customers get documented api/schema out of the box. / 002 don't worry about docli. you are writing tbls/openapi <-- enough information

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-002

Scope: track A, A4/A5

## ANC-026

Anchor: The OpenAPI spec of a generated project must type the request and response of every cron route.

> I ask he document them to tighten the product.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-003

Scope: track A, A1 #435

## ANC-027

Anchor: A generated project must create its SQLite schema through sqlx migrations, as it does for Postgres and MySQL.

> I ask he document them to tighten the product.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-003

Scope: track A, A2 #437

## ANC-028

Anchor: A generated project's test suite must fail when membership.toml disagrees with the migrated schema of any engine.

> I ask he document them to tighten the product.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-003

Scope: track A, A2 #437

## ANC-029

Anchor: Each operation's HTTP path, MCP tool name and CLI command words must come from one constant in api-types.

> I ask he document them to tighten the product.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-003

Scope: track A, A3 #433

## ANC-030

Anchor: A database's schema folder must hold one <engine>.tbls.json for each engine that database runs on.

> I don't know about using 'sqlite' as the name. what if an app has 2-3 sqlite bd? / so it docli would know sqlite+postgres were the same data and could coorlate the schema

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-006

Scope: track A, schema layout

## ANC-031

Anchor: A request field must be removable from one surface by a library attribute without removing it from the other surfaces.

> a6 produces a ssot and reduces chance of user error. as long as you can block items that aren't shared, it thing this is a big improvement.

Said by Rand, Rand in the phase-j planning conversation with pyr, 18 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-007

Scope: track A, A6

## ANC-032

Anchor: Each presentation in a generated project must add only one parity test and one smoke test.

> G4 Tested once. Operation behaviour is tested in Rust once. Screens are tested once against a fake client. Each presentation adds only a parity check and a smoke test.

Said by Rand, Rand's PRD docs/plans/phase-j/ui-presentations-prd.md (§3 G4), authored 17 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-017

Scope: track B, tests

## ANC-033

Anchor: The wizard must allow a project to be generated without the MCP App.

> anc-022 http-ui/mcp-app are optional

Said by Rand, Rand in the phase-j planning conversation with pyr, 19 Dec 2026, 2026-12-19. Status: locked. Version 2.

Summary: split from ANC-022

Scope: track B, scaffolding
