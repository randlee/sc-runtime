---
name: hexide-bd
version: 0.1.1
description: Run Hexide bead-based waves with /hexide-bd --lite or --swarm; modes choose the roster while sharing the same orchestration.
requires:
  cli:
    - name: bd
      minimum_version: 1.3.0
    - name: git
    - name: gh
    - name: atm
    - name: atm-bd
---

# Hexide BD

Invoke `/hexide-bd --lite` or `/hexide-bd --swarm`; select exactly one mode. Lite selects current team devs by `level:`; swarm uses a fresh dedicated `hexide-bd-dev` per crate and a per-wave `hexide-bd-architect`. Modes differ only in roster. Both follow `../../references/parallel-work.md` rule 2. QA and review run once after all wave work, never per bead.
`bd ready` determines readiness; follow ADR-HXB-0001 through fix-only convergence.
A module is an owned crate, package, repository, dependency or dependant.

## Step 1 — Verify CLI Installation

```bash
for c in bd git gh atm atm-bd; do command -v "$c" >/dev/null && echo "ok $c" || echo "MISSING $c"; done
bd version           # stop below 1.3.0
gh stack --version   # check gh-stack extension
```

Missing/off-PATH CLI: read `../../references/installation-and-troubleshooting.md` before proceeding; do not continue without the CLI.

## Scope

- **Wave 0** (scratch): beside planning, one agent per module, all parallel on one worktree, to a fixed contract.
- **Wave 1 onward**: `/hexide-bd --lite` or `/hexide-bd --swarm` after plan reaches trunk and trunk merges into integration; see `hexide-bd-planning`, `../hexide-bd-planning/references/start-and-transition.md`.

## Roles

| Role | Who | Lives |
|---|---|---|
| Lead | team lead | phase; executes cron-assigned land tasks |
| Architect | scripted `hexide-bd-architect`, named `hex-arch-<wave>` | one wave; restarts from wave in progress |
| Dev | `hexide-bd-dev` as `<level>-<short>-<prefix>` (swarm; lite: current dev by `level:`); f fast, n normal, h hard | first ready bead until none remain, then shutdown |
| Hexide reviewer | `hexide-bd-reviewer` per active vertical slice | one review |
| QA | project QA teammate and reviewers | wave QA beads |
| Oversight | agent speaking with owner | phase; receives escalated decisions |

Architects restart each wave, reading only files and beads.

## Wave Lifecycle

Bead briefs, dispatch and landing: `../../references/wave-lifecycle.md`; phase start/end: `../hexide-bd-planning/references/start-and-transition.md`; release status: `../../references/scripts-needed.md`.

1. **Plan.** Prepare single-module dev briefs (`../../references/dev-bead.md`), within/between-module edges, a Hexide report bead and QA beads blocked by dev beads; modules may have several ordered beads.
2. **Wave start.** Pour with sc-compose via `atm_bd.compose("pour", ...)` from `.beads/formulas/`, including `branch = scratch/phase-<x>-<wave>` and `worktree`; Pour during the current wave (Q25). At freeze, cut and dispatch wave N+1 from the frozen head. Freeze does not wait on CI; red wave-N CI becomes a wave-N+1 bead. At start the lead uses `/sc-git-worktree` to create a `/sc-gh-stack` layer on the pushed stack top, sets `base_commit`, and pushes the wave branch before dispatch. Open and link its PR after dev. Create worktrees in touched repositories; parallel worktrees follow `../../references/parallel-work.md` rule 9.
At freeze use `atm_bd.compose("attach", ...)` with `hexide-wave-end.formula.toml.j2`, its relations, frozen wave parent, `ref="wave_end"`, and wave, quality (qa-role member from atm members), mode, reduce, base_commit, frozen_commit, reviewer, architect and report_bead. Converge changed plans with `atm_bd.compose("repour", ...)`.
3. **Dev.** Hexide’s own cron closes parents bottom-up then assigns released ready beads to their pour-set assignees under REQ-HXB-0001 (`../../references/atm-bd-profile.md`). Commit and close per `../../references/commits.md`; request missing lower-module items, never edit them (`../../references/requests.md`).
4. **Hexide review.** Review the frozen head per ADR-HXB-0001; assign one reviewer/active vertical slice, scoped to developing boundaries. Require a cross-cutting reviewer for changed dependency edges, public ports or assigned larger scope. Reports are beads.
5. **QA.** Once after all wave work, never per bead; scope to wave, with full phase-end review. Apply ceremony screen and blast-radius triage to every QA's findings (`../../references/qa-and-review.md`).
6. **Architect.** After reviews, triage every finding per ADR-HXB-0001 and `../../agents/hexide-bd-architect.md`; rule on requests and answer/escalate decision beads (`../../references/decisions.md`). Carry the phase-wide removal table from `../../references/removal-accounting.md.j2` across waves and include it in the phase-end report; retain landed/kept/obsolete/pending dispositions and their evidence.
7. **Next wave.** Architect pours from static context and reviews, reports and ends; next wave gets a fresh architect.

Declare **mvp-done** when QA fixes are verified; run Hexide and `hexide-bd-simplify` loops with QA spot checks and end-to-end tests. Then follow phase landing in `../../references/wave-lifecycle.md`.

## Convergence

Follow ADR-HXB-0001 for freeze, fix/QA pairs, convergence and finding links. Decline churn; seek fewer real bugs and shrinking code.

## Sub-Agent Orchestration

Swarm roster lifecycle is unbuilt; the lead starts/stops roster devs by hand. Lite uses the current team. Spawn reviewers and simplify agents with `run_in_background: true`. Reviewers cannot build while devs build.

| When | Agent | Input | Returns |
|---|---|---|---|
| cron-ready dev bead | `hexide-bd-dev` as `<level>-<short>-<prefix>` | bead ID as ATM task ID | close JSON: status, commit, requests, issues |
| every wave | `hexide-bd-reviewer` | worktree, scope, report bead, mode, base_commit, reduce | JSON: finding beads, counts |
| after mvp-done | `hexide-bd-simplify` | worktree, one module, report bead | JSON: proposal beads, lines removable |
| leftover fix | `hexide-bd-dev` | fix bead in module | JSON: status, commit |

Coordinate builds/tests one at a time per worktree. Own worktrees are allowed at greater processor cost.

## Structured Status Contract

At wave end, send lead the JSON in `../../agents/hexide-bd-architect.md`.

## Rules

- Merge record updates to trunk, then cherry-pick to stack top. Never edit records on wave branches.
- No undocumented features: public items/behaviours absent from records are findings.
- Tests satisfy requirements. QA flags code without tests. This process never asks for more tests.
- No per-task QA or separate sanity agent: bead-ID commit and close-hook checks evidence bead closure.
- State lives in beads; no file tracks state.
- No owner questions during waves. Decisions are beads.

Implementation status/manual fallbacks: `../../references/scripts-needed.md`.
