# Phase l design (single source for scope; wave-N.md files are design notes, not scope)

Script-backed endpoints (Monty and Python) on CLI, HTTP and MCP; feature run-6e04.
Sprint beads under run-phase-l.waves-wave_1..4 are authoritative; contract signatures live in the contract beads (sc, ta).

## Boundary map

| Crate | Contract change | allowed_dependents / dependencies change |
|---|---|---|
| monty-invoke | async host fns; re-export sc_invoke Invoker/Job/JobKind/Output | + sc-script dependent |
| sc-command | AccessMode (no `server` gate); Ops::add_with_access | + sc-script dependent |
| sc-runtime-db-sqlx | SqlReader/SqlWriter on PostgresTx/MySqlTx | none |
| sc-storage | none | + sc-script dependent |
| sc-script (new) | ScriptHost, ScriptEngine, descriptor, runtime, PythonEngine, testing, python/ package | depends on sc-storage, sc-command, monty-invoke, sc-observability-types; never sc-invoke (ADR-RUN-0034) |
| template | script_endpoints + python_wheel answers; api-types script ops; store NamedQueries; service ScriptHost; daemon scripts; pyext | generated service gains sc-config and sc-observability-types edges (REQ-RUN-0354) |

## Wave table (computed from blocks edges)

| Wave | Sprint | closure | boundary | must_follow |
|---|---|---|---|---|
| 1 | l-1 mi | boundary | monty-invoke | — |
| 1 | l-2 cm | boundary | sc-command | — |
| 1 | l-3 sx | boundary | sc-runtime-db-sqlx | — |
| 1 | l-4 ta | contract | template | — |
| 2 | l-5 sc | contract | sc-script | cm (AccessMode) |
| 3 | l-6 se | boundary | sc-script | sc, mi |
| 3 | l-7 pe | boundary | sc-script | sc |
| 3 | l-8 ph | boundary | sc-script python | sc |
| 3 | gate rg | release gate (publisher, not a sprint) | — | mi cm sx sc se pe ph |
| 4 | l-9 ts | boundary | template store | ta, sx via rg |
| 4 | l-10 tg | integration | template | ta, se/pe/ph via rg |
| 4 | l-11 wh | boundary | template pyext | ta, rg |

Critical path: cm → sc → se → rg → tg = 4 sprints plus the release gate. Width 4 (waves 1, 3 incl. gate; wave 4: 3). Sprint count 11; must_follow edges 9 plus gate edges.
Past the 3-wave baseline: +1 for sc must_follow cm (AccessMode is a field type of CallContext and cannot be hoisted out of sc-command without moving a shared type into the wrong crate), and the release gate (R18: the template builds from published prereleases). Owner approval: decision bead run-phase-l.d2.

## Gates
run-phase-l.d1 (ADR-RUN-0034 ratification) blocks l-5 sc and so every sc-script and template sprint. Wave-1 mi, cm, sx, ta cite no Proposed ADR.

## Naming (hexide-bd-lite)
Sprint ids are pour ids run-phase-l.waves-wave_<w>.<short>, titles `l-<n>: <title>` with n unique; every sprint lands on integrate/phase-l (pr_target); no per-sprint branches. Recorded in .claude/project/quality-policy.md "Plan Naming".

## Dev common half
Follow .atm-bd/hexide-bd-lite/roles/hexide-bd-dev.md (edit only owned paths; implement stated signatures; real small code; tests satisfy records; request missing lower-module items). Start from cited prototype commits where given (kept code). Owner instruction (Rand, 2026-12-22): "Lock and complete phase"; intent docs/plans/phase-l/intent.md, anchors docs/plans/phase-l/anchors.json. Deterministic tests only (no sleeps or timing assertions). Never silence stderr in evidence. Retry limit 10 tries, 1 minute apart. Report: commits, commands with results, lines per path, deviations with reason.
