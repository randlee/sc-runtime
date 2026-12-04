---
name: hexide-swarm
version: 0.1.0
description: Build a phase in waves from beads, with one dev agent per module working in parallel on one worktree, a per-wave architect, a Hexide review every wave and QA scheduled with the wave. Required reading for the hexide-architect teammate and the lead. Use when the user says "/hexide-swarm start", "start the swarm", "run the next wave", or asks to have agents write all modules in parallel.
requires:
  cli:
    - name: bd
      minimum_version: 1.3.0
    - name: git
    - name: gh
    - name: atm
depends_on:
  hexide-architect: 0.x
  hexide-dev: 0.x
  hexide-reviewer: 0.x
  hexide-simplify: 0.x
---

# Hexide Swarm

Hexide: hexagonal architecture (ports and adapters) with onion-style layering, plus four rules: flat layers, data over code, errors as values, one source of truth.

This skill is a behavioural spec for named teammates. It runs from beads: nobody decides what is ready, `bd ready` answers it. The loop repeats until a wave results in zero changes.

"Module" means one unit with one owner: a crate, a package, another repository, a dependency or a dependant, in any language.

## Step 1 — Verify CLI Installation

```bash
for c in bd git gh atm; do command -v "$c" >/dev/null && echo "ok $c" || echo "MISSING $c"; done
bd version           # 1.3.0 or newer
gh stack --version   # the gh-stack extension
```

If a CLI is missing or not on PATH: **read `references/installation-and-troubleshooting.md` before proceeding.** Do not continue without it.

## Scope

- **Wave 0** (scratch) is written beside planning: one agent per module, all in parallel, on one worktree, to a fixed contract. `references/run-1.md` is the record of the first such run.
- **Wave 1 onward** starts on the signal `/hexide-swarm start`, after the plan has reached the trunk and the trunk has been merged to the integration branch (see the `hexide-planning` skill, `references/start-and-transition.md`).

## Roles

| Role | Who | Lives |
|---|---|---|
| Lead | the team's lead | the phase; dispatches from `bd ready`, lands the stack |
| Architect | `hexide-architect`, named `hex-arch-<wave>` | one wave; started by script, restarts from the wave in progress |
| Dev | `hexide-dev`, running as `<level>-<short>-<prefix>` (level: `f` fast, `n` normal, `h` hard), at most one per module | from its first ready bead until it has none; then shut down |
| Hexide reviewer | `hexide-reviewer`, one per active vertical slice | one review |
| QA | the project's QA teammate and its reviewers | the wave's QA beads |
| Oversight | the agent that speaks with the owner | the phase; receives escalated decisions |

No single agent is in charge across waves. The architect with the big picture restarts every wave and reads only files and beads.

## Wave Lifecycle

1. **Pour.** The wave's beads exist before work starts: dev beads (one module each, each holding a brief: `references/dev-bead.md`), edges between modules, the Hexide report bead, and the QA beads with edges from the dev beads.
2. **Worktree.** One worktree per wave, a new layer on top of the stack; a matching worktree in each other repository the wave touches.
3. **Dev.** The cron assigns every ready bead to its assignee, set at pour, launching that agent if it is not running; at most one agent per module, all modules at once (`references/atm-bd-profile.md`). Each agent commits its module with the bead id, closes the bead, then closes its task (`references/commits.md`). The close is denied while the bead is open or the agent has unread messages or pending acks. A missing item in a lower module is requested, never edited (`references/requests.md`).
4. **Hexide review.** Every wave: one reviewer per active vertical slice, scoped to the boundaries under development; a cross-cutting reviewer when the wave changes a dependency edge or a public port, or when a larger scope is assigned. Reports are beads.
5. **QA.** Starts when all of the wave's dev is complete. Light in early waves, full at the milestone; the ceremony screen and the blast-radius triage run on every QA's findings (`references/qa-and-review.md`).
6. **Architect.** Runs beside QA and takes findings as beads while they are filed. Rules on requests, answers or escalates decision beads (`references/decisions.md`), settles leftovers and makes the wave's final commit.
7. **Next wave.** The architect pours it from the phase's static context, the Hexide report and the QA results, reports, and ends. The next wave gets a fresh architect.

The phase declares **mvp-done** when all QA fixes are verified. After it: Hexide and `hexide-simplify` loops with QA spot checks, and end-to-end tests. The phase ends with the phase-ending review. The lead lands the stack.

## Sub-Agent Orchestration

Dev agents are roster members launched and shut down by the Hexide atm-bd profile, not spawned by a teammate. Reviewers and simplify agents are spawned with `run_in_background: true`. Concurrency is one dev per module; reviewers do not build while dev agents are building.

| When | Agent | Input | Returns |
|---|---|---|---|
| a dev bead is ready (by cron) | `hexide-dev` as `<level>-<short>-<prefix>` | the bead id as ATM task id | close report JSON: status, commit, requests, issues |
| every wave | `hexide-reviewer` | worktree, scope, report bead | JSON: finding beads, counts |
| after mvp-done | `hexide-simplify` | worktree, one module, report bead | JSON: proposal beads, lines removable |
| a leftover needs a fix | `hexide-dev` | a fix bead in that module | JSON: status, commit |

Builds and tests are coordinated across agents: one at a time per worktree. An agent may be given its own worktree instead, at the cost of more processor time.

## Structured Status Contract

At the end of each wave the architect sends the lead a message containing the fenced JSON defined in `agents/hexide-architect.md` (final commit, clean worktree, requests, leftovers, decisions, next wave, mvp-done).

## Rules

- Record updates merge to the trunk, then are cherry-picked to the top of the stack. Never edit a record on a wave branch.
- No undocumented feature: a public item or behaviour no record states is a finding.
- Tests are written to satisfy requirements. QA flags code without tests. Nothing in this process asks for more tests.
- No per-task QA and no separate sanity agent: the commit with the bead id and the close hook's checks are the evidence a bead closes on.
- State lives in beads. No file tracks state.
- Do not ask the owner questions during a wave. Decisions are beads.

## Status

The Hexide atm-bd profile (its cron script and close hook, each at most 100 lines), the launch and stop step, the pool table, the pour and the later helpers are specified in `references/` and are **not written yet**: see `references/scripts-needed.md`. Wave 0 has been run once, by hand (`references/run-1.md`). Wave 1 onward has not been run.
