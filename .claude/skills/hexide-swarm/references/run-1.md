# Run 1: the record this skill was written from

The first run of the swarm was done by hand on 29 Nov 2026 in the sc-agent repository (branch `scratch/phase-n`, ten modules, one agent per module on one worktree). The owner: "The entire process of hexide swarm we literally just did on the scratch repos." This file is what happened, not what should happen; the skill is the rule.

## Steps, in the order run

| # | Step | Since changed to |
|---|---|---|
| 1 | Start from approved code: a worktree off the trunk with the last integration branch merged in. This is wave 0 | Runs beside planning |
| 2 | Base modules first (schema, types): written, reviewed, corrected, compiling and final | |
| 3 | Upper modules in parallel against the final base, one agent per module, base read-only | Dispatch from `bd ready`, edges between modules |
| 4 | Move duplicated code down to the lowest module that can hold it without naming an adapter | |
| 5 | Fix pass | |
| 6 | Hexide review of all layers: read-only reviewers per layer group plus one cross-cutting | Reports are beads; scope is the boundaries under development |
| 7 | Owner decisions as a short numbered list; the rest into one fix list | Decisions are beads; the owner is not asked between waves |
| 8 | Fixes in non-intersecting passes in dependency order; verify and commit after each | The architect pours the next wave from the static context, the Hexide report and QA |
| 9 | Commit every wave with a detailed message: what changed, what was verified, what was not | Dev commits carry the bead id; the architect makes the final commit |
| 10 | Pull request from wave 0 to the integration branch for owner review | |
| 11 | Further waves as a stack on the integration branch, one layer and one worktree per wave, lower layers frozen | |
| 12 | CI fixes and dead-code removal as their own layers, one named writer each | |
| 13 | QA against the records; findings split into bugs and non-bug gaps | QA poured with the wave; light early, full at the milestone |
| 14 | Record updates from the non-bug gaps, decided by the owner | Merge to the trunk, cherry-pick to the top of the stack |
| 15 | Phase-ending review | |

## Numbers

- 10 agents in wave 0; a common brief plus one task each.
- 4 read-only reviewers (three layer groups and one cross-cutting).
- 8 fix passes after the review.
- At the frozen wave 0: 211 tests passing in the workspace, lint clean, boundary lint 0 findings, the consumer contract suite 76 of 76.

## What went wrong

| What | Rule in the skill that answers it |
|---|---|
| 158 tests passed while no real send could work (request paths lacked a leading "/"); the consumer-facing suite found it | The bead's commands include the consumer-facing checks that exist; QA flags code without tests |
| Approved behaviour was redesigned without being read (values fixed at construction instead of per send); four passes to undo | Dev: copy working code and change only what the bead changes. Records govern |
| The formatter and CI's own commands were never run locally; local flags and language version differed from CI's | The bead's commands are CI's commands |
| No commits for the first waves | Every dev bead commits with its id; the wave ends on a final commit |
| Size was estimated at about half of what was built | Not answered. Open |
| A legacy module was left in the workspace not compiling | The wave's final commit must build |
| The architect added things nobody asked for (an error category, a default) | No undocumented feature; the architect edits no product code |
| Every base-module signature change broke the modules above it until a later pass caught up | Requests and edges order base changes; intermediate commits need not build |
| Work was dispatched by hand with no beads, so monitoring saw none of it | Everything is a bead |

## Not verified by run 1

Bead-driven dispatch, the proof of completion, dev commits on a shared worktree, the request path, QA poured with the wave, the per-wave architect and its restart, mvp-done, simplify. None of these has been run.
