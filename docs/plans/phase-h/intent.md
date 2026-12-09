# Intent - sc-runtime phase-h

Written 6 Dec 2026 by arch-ai from Rand's rulings of 6 Dec and the phase-h PRD (`sc-cron-split-prd.md`). Approved by Rand on 6 Dec 2026 ("Intent approved").

## What this phase is for

sc-runtime is a scaffolding toolkit: reusable crates that follow Hexide patterns, which apps compose. It is not a final application. Every crate must be a general solution, not one shaped by a single caller.

Phase-g shipped working storage and cron, but they are over-built. sc-cron and sc-cron-commands hold 11,490 production lines for a feature whose optimal size is about 2,000. Process, Python and Monty each carry their own run, failure and environment handling, and the storage traits exist twice, once for async and once for blocking. Phase-h makes these areas small, modular and general, and removes the duplication.

The line budget is the expected optimal size of each design, not a growth cap. An implementation over budget has the wrong design (specific where it should be general), and the fix is to redesign it, not to raise the limit.

## Goal

1. **One general way to run a hook.** Any app runs a process, Python or Monty hook through one `Invoker` trait. Each hook takes a JSON input and an explicit environment, and returns JSON lines the app parses as actions. Cron is one caller; `atm task`-style hooks are the next.
2. **A thin cron.** A schedule table, a due-time loop and six commands, running jobs through whatever invokers the app registers.
3. **One storage contract.** `Reader`, `Writer` and `Transactional`, written once for async and once for sync in separate folders. Storage is the only sync code: sc-invoke, monty-invoke and sc-cron are async only (a sync CLI that runs a Monty script uses upstream's `monty` binary through the process invoker). The same contract serves rusqlite and sqlx, and is broad enough to replace beads-cache's own storage. Raw SQL is an extension.
4. **Less code by removing duplication.** Cron, invoke and Monty go from 11,490 production lines (sc-cron 10,779 + sc-cron-commands 711) to about 2,200 in three crates (sc-cron 900, sc-invoke 600, monty-invoke 700). The storage traits go from 682 to about 550. Scratch sketches on 6 Dec measured sc-invoke 543, monty-invoke 414, sc-cron 532 and the storage traits 303 production lines; they are partial and do not certify the budgets. No capability Rand asked for is removed. The SQLite writer (3,922, an atm-core copy kept for performance) is unchanged and not counted here.
5. **Performance on the controlled host.** Across 11 SQLite runs, the write median is at least 140,000/s and the transaction median is at least 24,000/s, with zero transaction errors. Hook warm and cold medians stay within the configured ceilings: Monty 0.5/0.25 ms, Python 3.11 and 3.15 60/60 ms, and bash 8/8 ms.

## Deliverables

| # | Deliverable | Records | Done when |
|---|---|---|---|
| H1 | **sc-invoke:** `Invoker` trait, registry, process and Python invokers, JSON-in and JSON-lines-out, explicit environment, timeout and cancel that kill the process tree. | REQ-INV-0001..0009 | Process and Python hooks run through `&dyn Invoker`; process-tree cleanup is proven with controlled tests. |
| H2 | **monty-invoke:** a Monty invoker that caches compiled scripts per invoker, runs each call on a fresh heap, and calls host functions the app registers. | REQ-MINV-0001..0005 | A Monty hook runs through the same trait; a repeated source compiles once. |
| H3 | **Thin sc-cron:** table, loop, six commands, `CronApp` for environment and results, optional logging. | REQ-CRON-0101..0112 | The generated daemon runs a process and a Monty schedule end to end; sc-cron-commands is deleted. |
| H4 | **Storage contract:** `Reader`/`Writer`/`Transactional` in `async/` and `sync/`, conformance suite on SQLite and sqlx, raw-SQL extension on SQLite. | REQ-STO-0101..0106, REQ-DBSQ-0101 | Both adapters pass one conformance suite; the old ten traits are gone. |
| H5 | **Record attributes:** public storage items name their record with `#[sc_lint(record(...))]`. | REQ-STO-0106 | sc-lint reports zero public storage items without a record. Needs the directive in sc-lint first. |
| H6 | **Benchmarks:** the SQLite write campaign and the hook latency campaign on the release source. | NFR-RUN-0101 | Reports are in `site/reports/` at the release prerelease tag. |
| H7 | **Size gate:** per-crate budgets enforced in CI. | NFR-RUN-0102 | A pull request over budget fails. |

**Order:** H4 first (cron and every future consumer build on it), then H1, then H2 and H3 in parallel, then H6. H5 and H7 run alongside.

## Out of scope

Each item below needs Rand to open it before any work starts.
- Overlap policies other than skip (queue, cancel-and-restart).
- Run history beyond the last run, and storing hook output.
- Command admission and authorization of process specs.
- A Python wheel for raw SQL.
- Migrating 0.5 cron rows; there is no 0.5 compatibility.
- Changes to sc-config, transports, the command pattern or the daemon beyond wiring the new crates.
- **No new records** beyond the PRD's. A review finding that assumes a requirement "should" exist is not a reason to add one.

## How the phase runs

1. Records are in the repo (PRD section 5), checked by judge-jev.
2. A size sketch per crate sets the budgets; Rand freezes them before code.
3. The phase runs on the /hexide-bd-lite process (the `hexide-bd` skill from randlee/hexide-bd, installed in this repo under `.claude/skills/hexide-bd`), in waves.
4. Every wave is frozen at its end and gets hexide-review on every crate it touched, plus quality-mgr. hexide-review runs `--aggressive` on every wave, the final wave included (Rand, 2026-12-07); the final phase review mode is unchanged. The `reduce` input for `--aggressive` is sc-cron, sc-invoke, monty-invoke and sc-storage with their budgets as targets.
5. hexide-bd-architect triages every finding from each wave's QA and hexide-review against this intent, and stops work the intent does not need. Triaged findings become the next wave.
6. A wave is not closed until its hexide-review report and the architect's triage of all its findings exist. Dev work does not wait for review or triage: the next wave's dev beads start at freeze while reviews catch up (Rand, 6 Dec: "devs keep working, critical review catches up w/ them. having dev sitting around while review and triage is a big waste of time."). Blocking fixes from triage jump ahead of the running wave's remaining work; minor fixes run after it.
7. Loops only remove complexity (Rand, 6 Dec: "The only thing loops should do is REMOVE complexity"). A review, fix, triage or redesign round must not add net production lines, public items or dependencies. A finding that would add any of these is rejected at triage, or goes to Rand if a record requires it.
8. A crate over budget is redesigned toward the general solution. A limit raise goes to Rand with its value and the options considered.

## Anchors

To be captured from Rand's approval of this document.
