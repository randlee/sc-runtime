# Intent - sc-runtime phase-g (release described by this phase)

Written 4 Dec 2026 by arch-ai. Approved by Rand 4 Dec 16:56 with one change: beads-cache stores all of its data through the high-performance writer, not only cron. Rand 16:58: "Beads cache is consumer, no bd cache schema on sc-runtime." sc-runtime stays generic; beads-cache defines its own row types and does its own migration in its own repo.

## What this phase is for

sc-runtime exists so that 10 to 20 apps share one storage, cron, config and command layer (PRD section 1). Phase-g delivers the storage half of that promise:
- SQLite storage built on atm-core's proven writer.
- Cron storing its schedule in the app's own database.
- Postgres and MySQL behind the same trait.

beads-cache has been blocked for weeks waiting on SQLite + sc-cron, so that part comes first.

The phase also shrinks the code base. Every line added must be approved in the plan with its value; everything else gets reviewed for removal.

## Goal

1. **Unblock beads-cache.** This release gives beads-cache what it needs to store ALL of its data (its cache tables and its cron schedule) through `Storage<T>` on the atm-core SQLite writer, replacing its own rusqlite store (bd-cache-store) and its vendored copy of sc-cron. Rand: "why doesn't beads-cache use the high performance writer with its data?"
2. **Production code at least 10% below** develop plus the additions Rand approves in the plan. Measured with sc-lint production lines; test code is not counted.

## Deliverables

| # | Deliverable | Source | Done when |
|---|---|---|---|
| D1 | **SQLite writer = atm-core's**, copied, with only the minimal adaptation needed to compile and fit the trait. | PRD-STO-3, PRD-STO-4; copy-first (REQ-HXB-0007) | The copy is in `sc-runtime-db-sqlite`; every deviation from atm-core has a recorded reason. |
| D2 | **`Storage<T>`** on SQLite: read and write `T`, nothing more in the base. A table that needs more gets an extension over the base. | PRD-STO-1, PRD-STO-5 | A row type is stored and read on SQLite through the trait. |
| D3 | **Atomic unit** on SQLite: several row operations commit together, with consumer-defined retry. Only what sc-cron needs is built now. | PRD-STO-6, PRD-STO-7, PRD-STO-8 | sc-cron's multi-row updates commit or roll back as one. |
| D4 | **sc-cron on `Storage<CronRow>`**, in the app's database (SQLite by default), with no connection of its own. | PRD-CRON-2, PRD-CRON-3, PRD-CRON-4 | sc-cron opens no database; its old SQLite store code is deleted; beads-cache's data and cron schedule share one database through the writer. |
| D5 | **Historical phase-g target:** the write-rate target set on 4 Dec. The current release criteria are in NFR-RUN-0101: 11 SQLite runs with write and transaction medians of at least 140,000/s and 24,000/s and zero transaction errors. | Rand, 4 Dec; superseded by NFR-RUN-0101 | A committed campaign summary at the release commit. |
| D6 | **Postgres and MySQL** through sqlx, interchangeable with SQLite behind `Storage<T>`. | PRD-STO-2 | The same row type round-trips on Postgres and MySQL. |
| D7 | **Removals** found by the aggressive reviews of waves 1 and 2, across all crates. | Rand 4 Dec: "every line of code has exponential cost"; the −10% goal | Each removal is a bead with its line count and lands in the next wave. |
| D8 | **Release this phase** of the changed crates. | — | Published, with GitHub Release and wheels. |

**Order:** D1 → D2 → D3 → D4 → D5 is the beads-cache path and runs first. D6 follows. D7 runs alongside from wave 1.

## Out of scope

Each item below needs Rand to open it before any work starts.
- **PRD section 9 items:** database synchronization, the exact `Storage<T>` method set beyond read and write, how `T` maps to a table beyond what D2 needs, migration ownership, and the transaction future's analyzer.
- **No changes to:** the command pattern, Monty, sc-config, transports or the daemon.
- **No new records** beyond what D1 to D8 need. A QA or review finding that assumes a requirement "should" exist is not a reason to add one.

**Generated apps (template) on the new adapters** are in: Rand's decision 4 (4 Dec, in `plan-d1-d5.md`) makes the new storage a generated app's only storage. Item 9, run-y80p.

## How the phase runs

1. Records for D1 to D8: minimal, each traced to a PRD line or a Rand statement, checked by judge-jev.
2. Plan from the records: each item has what Rand gets and an estimated production-line cost. Rand approves, and the approved total sets each crate's line limit, enforced by sc-lint in CI.
3. Waves on hexide-bd:
   - One wave at a time, frozen at its end.
   - After each wave, quality-mgr and hexide-bd-reviewer review it: aggressive in waves 1 and 2, normal in the middle, conservative in the final wave.
   - hexide-bd-architect, not the lead, triages every finding and stops unneeded work at the record.
   - Findings become the next wave.
4. Any line-limit increase goes to Rand with its value and the options considered.

## Anchors

To be captured from Rand's approval of this document.
