# Anchors - phase-m

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-m/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | locked |  | 2026-12-26 |
| ANC-002 | locked |  | 2026-12-26 |
| ANC-003 | locked |  | 2026-12-26 |
| ANC-004 | locked |  | 2026-12-26 |
| ANC-005 | locked |  | 2026-12-26 |
| ANC-006 | locked |  | 2026-12-26 |
| ANC-007 | locked |  | 2026-12-26 |
| ANC-008 | locked |  | 2026-12-27 |
| ANC-009 | locked |  | 2026-12-27 |
| ANC-010 | locked |  | 2026-12-27 |
| ANC-011 | locked |  | 2026-12-27 |

## ANC-001

Anchor: sc-runtime's library crates and its generated template apps use sc-error for their errors, so an error passes between crates without per-crate conversion code.

> incorporate sc-error into sc-runtime and set it up so that our consumers use it as well.  The goal of sc-error was to simplify error passing between crates.

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-002

Anchor: Each sc-runtime library crate declares its error codes once with sc_error::error_codes!, and that generated enum is the crate's one error enum, replacing its hand-written error type; errors cross crate boundaries as sc_error::Error through ?, with no conversion code between crates. ADR-RUN-0006 and NFR-RUN-0009 are amended to name sc-error.

> yes to all 6 (Q1: each crate declares codes with error_codes!; its generated enum is the one error enum; cross-crate as sc_error::Error via ?)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-003

Anchor: The CLI, HTTP and MCP return the sc-error/1 JSON document for a failed operation in place of the OpError wire form; the npm UI package is updated in the same phase, and the release carries upgrade notes for the breaking change.

> yes to all 6 (Q2: switch the wire form to sc-error/1; npm UI moves in the same phase; upgrade notes)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-004

Anchor: sc-runtime depends on sc-error with a minimum version of 0.2.0 and no upper bound; phase-m code merges only once sc-error 0.2.0 is published on crates.io.

> yes to all 6 (Q3: sc-error >= 0.2.0, no upper bound, after the sc-compose team publishes 0.2.0)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-005

Anchor: The generated template's crates depend on sc-error directly and declare their own codes with sc_error::error_codes!; sc-runtime does not wrap or re-export sc-error, and the template has no option to generate without it.

> yes to all 6 (Q4: template depends on sc-error directly; no wrapper or re-export; no opt-out option)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-006

Anchor: Every published sc-runtime crate (sc-command, sc-storage, sc-runtime-db-sqlite, sc-runtime-db-sqlx, sc-invoke, monty-invoke, sc-script, sc-config, sc-cron, sc-transport, sc-runtime, sc-runtime-desktop), the template and the npm UI package adopt sc-error; script failures (Python exceptions and Monty errors) become sc-error codes.

> yes to all 6 (Q5: all published crates, template and npm UI; script failures as sc-error codes)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-007

Anchor: Phase m runs in three waves: wave 1 sc-command (the shared error path and wire form), sc-storage and sc-invoke, reviewed aggressive; wave 2 the remaining crates, reviewed normal; wave 3 the template, the npm UI package, error-code docs and upgrade notes, reviewed conservative.

> yes to all 6 (Q6: three waves; aggressive, normal, conservative)

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-26, 2026-12-26. Status: locked. Version 1.

## ANC-008

Anchor: Phase m prototypes sc-error's Python support and TypeScript support as separate modules (their own crate or package each), depending on sc-error and on nothing in sc-runtime, so each can move unchanged to the sc-error repository; sc-runtime's script endpoints and npm UI package consume them.

> We can build Python and typescripts on the new repo, I would recommend prototyping these as separate modules/tools as part of your plan and we will move to sc-error repo.

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-27, 2026-12-27. Status: locked. Version 1.

## ANC-009

Anchor: Phase m builds an HTTP extension for sc-error as a separate module, depending on sc-error and on nothing in sc-runtime, that maps an sc_error::Error to an HTTP response (status and sc-error/1 body), so it can be added to sc-error; sc-runtime's HTTP transport uses it.

> We should also build http extensions that can be added to sc-error.

Said by Rand, Rand to pyr@run, phase-m intake discussion, 2026-12-27, 2026-12-27. Status: locked. Version 1.

## ANC-010

Anchor: Phase m builds a CLI extension for sc-error as a separate module, depending on sc-error and on nothing in sc-runtime, that maps an sc_error::Error to a process exit code and renders it to stderr as text (message, hints) or as the sc-error/1 document; sc-runtime's generated CLI uses it, and sc-command keeps no exit-code table.

> You can build a cli extension as well if it is a cleaner design.

Said by Rand, Rand to pyr@run, phase-m intake; pyr chose the CLI extension as the cleaner design (one exit-code and stderr rendering shared by every CLI instead of a table in sc-command), 2026-12-27. Status: locked. Version 1.

## ANC-011

Anchor: The sc-error extension modules are crates/sc-error-http, crates/sc-error-cli, crates/sc-error-py and packages/sc-error-ts, each a self-contained folder with its own tests and docs and no path into sc-runtime. Each is published from sc-runtime under that final name at version 0.2.0, the same version as sc-error, and its ownership moves to the sc-error repository later.

> Yes.  Use same version as sc-error 0.2.0

Said by Rand, Rand to pyr@run, phase-m intake: yes to Q9 (names and places) and Q10 (publish from sc-runtime, ownership moves to the sc-error repo later), 2026-12-27. Status: locked. Version 1.
