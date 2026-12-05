# The transition from planning to the swarm

Trunk needs enough plan for tools to know work started and consistent first-draft records. After transition, monitoring and dispatch run unattended.

## Before: wave 0

Write the wave-0 scratch build alongside planning on the integration branch, as the phase stack's first layer. Neither waits for the other.

## The transition, in order

1. Plan checks exit 0; no plan-review finding remains open.
2. Complete the plan PR into trunk.
3. Merge trunk into integration, already holding wave-0 work.
4. Signal `/hexide-bd --lite` or `/hexide-bd --swarm`.
5. The planner pours wave 1’s dev and Hexide and quality-mgr review beads per `/hexide-bd` step 2; reviews depend on dev. Follow `../../../references/parallel-work.md` rule 9 for wave sizing and parallel work. Pour subsequent waves during the current wave: new work goes in the new wave; wave n-1 finding fixes go in wave n, with a non-blocking `related` link to each finding (ADR-HXB-0001).
6. Run `atm-bd start --phase <x>`. It reads `./.atm-bd/phase-<x>.toml` for team, plugin, hooks and cron, runs start checks, then calls plugin start only if all pass. After plugin start returns, register each declared hook, atm_bd’s shared Q32 assignment cron for both `--lite` and `--swarm`, and any other declared schedules for the phase-file team, setting `--cwd` to repository root. Once released, register the shared cron by hand until the phase-file template exists. Key hooks by `(team, phase, hook)` and cron schedules by `(team, phase, name)`; no global hook.
7. The planner launches the first architect, `hex-arch-1`, with the start script.

A phase hook applies only if the task id is a bead in the registered cwd's database, has a stage: label, and its metadata phase names a phase file in that cwd's .atm-bd/. Hooks never walk parents or use the caller's current directory. After step 7, declared dispatch-cron ticks read the bd cache, close parents whose children are all closed (never leaves), bottom-up in one pass (ADR-ABD-0004, REQ-ABL-0027), then run the shared Q32 assignment pass and Hexide builder (`../../../references/atm-bd-profile.md`). Each tick finishes within the 30-second cron budget.

## Phase end

Run `atm-bd stop --phase <x>`: read the same config, disable phase hooks and end phase cron schedules for the phase-file team, then call plugin stop. Each phase config names one team; a second team needs its own phase file, start and stop (ADR-ABD-0001). Start and stop are safe twice; restart is start after stop. No pause command.

## Record updates after the transition

Swarm record changes merge to trunk first, then cherry-pick to stack top. Never edit records on wave branches.

## What the tools read on the trunk

The phase file (`.atm-bd/phase-<x>.toml`, naming the hexide plugin class in `[plugin] profile`), intent, anchors, records, and integration branch. The plan lives in beads. Nothing else from planning lands on trunk.

Implementation status and manual fallbacks: `../../../references/scripts-needed.md`.

## Related documents

Look up ADR-ABD-0001, ADR-ABD-0003, ADR-ABD-0004, REQ-ABL-0027, REQ-ABD-0001 through REQ-ABD-0004, ADR-HXB-0001 and ADR-HXB-0002 through `records.md`. Graph and wave loop: `../../../references/parallel-work.md`.
