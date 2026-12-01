# The transition from planning to the swarm

The owner's requirement: enough of the plan must reach the trunk that the tools know the work has started and the records are a consistent first draft; after the transition, monitoring and automatic dispatch run without a person.

## Before: wave 0

The wave-0 (scratch) build is written beside planning, on the integration branch. It is the first layer of the phase's stack. It does not wait for the plan and the plan does not wait for it.

## The transition, in order

1. The plan checks exit 0 and no review finding on the plan is open.
2. The plan pull request is completed into the trunk.
3. The trunk is merged into the integration branch, which already holds the wave-0 work.
4. The start signal is given: `/hexide-swarm start`.
5. The planner pours the wave-1 formula: the wave's dev beads, one module per bead, with their edges, and the wave's QA and report beads.
6. The planner launches the first architect, `hex-arch-1`, with the start script.

After step 6, `bd ready` returns work and the cron launches and assigns each ready bead's assignee, at most one agent per module.

## Record updates after the transition

A record change found during the swarm merges to the trunk first, then is cherry-picked to the top of the stack. Records are never edited on a wave branch.

## What the tools read on the trunk

The phase file (`.atm-bd/phase-<x>.toml`, naming the Hexide profile), the intent, the anchors, the records, and the integration branch. The plan itself is in beads. Nothing else from planning lands on the trunk.

## Status

Steps 5 and 6 need the pour and the architect start, and dispatch needs the Hexide atm-bd profile; all are **not written yet** (`../../hexide-swarm/references/scripts-needed.md`).
