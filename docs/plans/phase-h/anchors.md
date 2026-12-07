# Anchors - phase-h

Constraints captured during planning. Each anchor is a testable statement written by the orchestrator and approved by the user; the user's verbatim words are kept beneath it as provenance. Every anchor is judged at the planning gate and again at the development gate. Edit `anchors.json`, not this file; this file is rendered.

Intent: `docs/plans/phase-h/intent.md`

| ID | Status | Summary | Stated |
| --- | --- | --- | --- |
| ANC-001 | locked | reusable Hexide crates | 2026-12-06 |
| ANC-002 | locked | general and small | 2026-12-06 |
| ANC-003 | locked | Monty general, cron string in a table | 2026-12-06 |
| ANC-004 | locked | cron commands and job kinds | 2026-12-06 |
| ANC-005 | locked | failure is message + status | 2026-12-06 |
| ANC-006 | locked | sync/async by feature | 2026-12-06 |
| ANC-007 | locked | separate env per invoke | 2026-12-06 |
| ANC-008 | locked | no daemon env inheritance | 2026-12-06 |
| ANC-009 | locked | at-least-once is fine | 2026-12-06 |
| ANC-010 | locked | enable/disable | 2026-12-06 |
| ANC-011 | locked | hooks return JSON lines | 2026-12-06 |
| ANC-012 | locked | logging default, can be off | 2026-12-06 |
| ANC-013 | locked | no sync invoker | 2026-12-06 |
| ANC-014 | locked | wave review and triage | 2026-12-06 |
| ANC-015 | locked | loops only remove | 2026-12-06 |

## ANC-001

Anchor: Each phase-h crate is a reusable library that follows Hexide patterns and contains no application-specific code.

> sc-runtime is scaffolding and re-usable crates following hexide patterns

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 3.

> keep it moving; Hexide review --aggressive EVERY wave and triage.

Amended by Rand 2026-12-07 (direct instruction relayed by apyr): the final wave is aggressive too; the final phase review mode is unchanged.

Summary: reusable Hexide crates

Scope: all phase-h crates

## ANC-002

Anchor: Each phase-h crate implements the general solution at its smallest size; a crate over its budget is redesigned toward the general solution instead of growing.

> a 1200 line optimal feature isn't 5000 lines. The 5000 line version will not perform better, be more modular, extensible. It is worse in every metric. I want general solution (small) not specific solution.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: general and small

Scope: sc-cron, sc-invoke, monty-invoke, sc-storage, sc-runtime-db-sqlite

## ANC-003

Anchor: monty-invoke runs Monty for any caller through the general Invoker trait and does not depend on sc-cron; sc-cron stores each cron string in a table row.

> Monty is the only thing I really want + a table to save the cron string. Monty should be a general solution though, not cron only.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: Monty general, cron string in a table

Scope: monty-invoke, sc-cron

## ANC-004

Anchor: sc-cron provides add, list, remove and trigger, and schedules can launch process, Python and Monty jobs.

> Sure, I need add,list,remove,trigger. Launch a process/python/monty

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: cron commands and job kinds

Scope: sc-cron, sc-invoke, monty-invoke, generated daemon

## ANC-005

Anchor: A failed run is reported as an error message plus an exit status or error kind; no further failure machinery is built.

> Failure, 'error message + exit status'. Is sufficient.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: failure is message + status

Scope: sc-invoke, monty-invoke, sc-cron

## ANC-006

Anchor: Where a crate offers both sync and async code, Cargo feature flags select them.

> sync/async should be feature flagged

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: sync/async by feature

Scope: sc-storage, sc-runtime-db-sqlite

## ANC-007

Anchor: Each invocation receives its own environment map passed in explicitly by the caller.

> Every invoker gets a separate env

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: separate env per invoke

Scope: sc-invoke, monty-invoke, sc-cron

## ANC-008

Anchor: A hook's child process does not inherit the daemon's environment.

> Daemon env is dangerous

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: no daemon env inheritance

Scope: sc-invoke

## ANC-009

Anchor: After a daemon crash a scheduled job may run twice; no exactly-once machinery is built.

> Running 2× on crash OK

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: at-least-once is fine

Scope: sc-cron

## ANC-010

Anchor: Every schedule can be enabled and disabled.

> Every scheduled item has enable/disable.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: enable/disable

Scope: sc-cron, generated daemon

## ANC-011

Anchor: A hook returns JSON lines that the calling app parses as actions, so hooks never call a CLI or post to HTTP.

> we really want to return jsonl[] from hook calls. in atm, the jsonl[] is parsed as input. this eliminates the hook invoking the atm-cli or posting to http.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: hooks return JSON lines

Scope: sc-invoke, monty-invoke, sc-cron, generated daemon

## ANC-012

Anchor: Run logging is on by default, the app can turn it off or limit it to errors, and benchmarks run with logging off.

> logging should be defaut w/ ability for user to disable or only log on error if it impacts performance. i.e. no logging for benchmarks

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: logging default, can be off

Scope: sc-cron, benchmarks

## ANC-013

Anchor: sc-invoke, monty-invoke and sc-cron have no sync API; a sync CLI that runs a Monty script goes through the process invoker.

> i don't see a realistic 'sync' invoker unless we wanted a cli which invoked a monty script.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: no sync invoker

Scope: sc-invoke, monty-invoke, sc-cron

## ANC-014

Anchor: Every phase-h wave, the final wave included, has a hexide-review --aggressive bead, and every wave has a hexide-bd-architect triage of its QA and hexide-review findings.

> We must have hexide-review --aggressive on all waves (excluding the final which is conservative). hexide-bd-architect triage of every wave qa + hex-review findings mandetory.

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: wave review and triage

Scope: phase-h waves

## ANC-015

Anchor: Each review, fix, triage or redesign round removes complexity and adds no net production lines, public items or dependencies.

> The only thing loops should do is REMOVE complexity

Said by Rand, Rand's verbatim words, relayed by arch-ai to the phase-h planner on 6 Dec 2026; original message time not given, 2026-12-06. Status: locked. Version 2.

Summary: loops only remove

Scope: phase-h review and fix rounds
