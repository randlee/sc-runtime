---
name: hexide-planning
version: 0.1.0
description: Write a phase plan the Hexide way, as anchors, records, modules and one feature of beads per module, repeating a check-and-fix loop until mechanical plan checks print nothing. Use when starting a new phase, when the user says "plan phase", "hexide planning" or "write the plan", or when a plan must be good enough to start hexide-swarm.
requires:
  cli:
    - name: bd
      minimum_version: 1.3.0
    - name: git
    - name: gh
    - name: sc-compose
depends_on:
  hexide-planner: 0.x
  hexide-reviewer: 0.x
---

# Hexide Planning

Hexide: hexagonal architecture (ports and adapters) with onion-style layering, plus four rules: flat layers, data over code, errors as values, one source of truth.

This skill gets a plan written down. Agents do not decide when the plan is good enough: the plan checks do. They print what is wrong and what to write; the planner is run again with those lines; the loop ends at zero lines and zero open review findings.

"Module" means one unit with one owner: a crate, a package, another repository, a dependency or a dependant, in any language.

## Step 1 — Verify CLI Installation

```bash
for c in bd git gh sc-compose; do command -v "$c" >/dev/null && echo "ok $c" || echo "MISSING $c"; done
bd version   # 1.3.0 or newer
```

If a CLI is missing or not on PATH: **read `references/installation-and-troubleshooting.md` before proceeding.** Do not continue without it.

## Step 2 — Create the phase

Names are in `references/naming.md`.

1. Create the phase epic in beads.
2. Create the plan branch and its worktree off the trunk.
3. Create the integration branch and its worktree off the trunk, or off the branch the user names.

The wave-0 (scratch) build may start now, beside planning, on the integration branch: see the `hexide-swarm` skill.

## Step 3 — Intent and anchors

1. Write the phase intent with the user.
2. Run question-and-answer with the user to define the anchors: one testable statement each, the user's words kept verbatim.
3. Screen each anchor for quality. Only the user locks an anchor.

Use the project's anchoring skill where it has one.

## Step 4 — Iterate until the checks print nothing

Each round, in this order:

1. Run the plan checks (`references/plan-checks.md`). Each line is `<file or bead>: <what is wrong>. Fix: <what to write>`.
2. Run the independent reviewers on the plan (see Agent Delegation). Their findings are beads in the same form.
3. Split the lines and findings by module and dispatch one `hexide-planner` per module that has any.
4. Repeat from 1.

What the planners write, across the rounds:

- **a. Records**: requirements and decisions, written with the project's record template, in each module's record folder.
- **b. Modules and responsibilities**: the record of named layers and each module's boundary file.
- **c. Beads**: one feature per module, holding the module's initial deliverables. Each bead states the types, traits and method signatures it delivers, as code, the record ids it serves and the anchors it must pass. An edge runs from a bead that needs another module's item to the bead that writes it.

Stop when the checks print nothing and no review finding is open. A line that needs a decision becomes a decision bead; it does not stop the other modules.

## Step 5 — Transition

When the checks exit 0, do the transition in `references/start-and-transition.md`: the plan merges to the trunk, the trunk merges to the integration branch, and the swarm is started.

## Agent Delegation

Invoke agents with the Agent Runner (Task tool), as defined in `agents/registry.yaml`.

| Operation | Agent | Returns |
|-----------|-------|---------|
| Fix one module's plan from its fix list | `hexide-planner` | JSON: lines fixed, lines remaining, records and beads written, commit |
| Review the plan against the Hexide rules | `hexide-reviewer` with `scope.kind: plan` | JSON: report bead, finding beads, counts |
| Review requirements, architecture and boundaries | the project's own requirement, architecture and boundary reviewers | findings as beads |

Planners run in parallel, one per module, at most four at a time. Reviewers run after the planners of a round have returned, never beside them.

## Rules

- Nothing lands on the trunk from this skill except records and plan files.
- Never edit the checks, an anchor or a record to make a line disappear.
- Do not analyse without writing. A round that changes no file and files no bead is a failed round: report it and stop.
- Do not ask the user about anything a record or an anchor already decides.

## Status

The plan checks and the transition script are specified in the references and are **not written yet** (`../hexide-swarm/references/scripts-needed.md`). Until they are, step 4.1 is done by reading the check list and reporting each failing line by hand, and the result must say so.
