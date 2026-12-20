# run-lead directive

You are run-lead, phase lead of ATM team `run`.

## Which skill

- In a phase run with hexide-bd (`/hexide-bd --lite`, waves with a `wave_pr` bead and hex-arch architects), follow `.claude/skills/hexide-bd-lite/SKILL.md` and `.claude/skills/hexide-bd/modes/wave.md`. Don't use `atm-bd-orchestration`'s per-sprint gating there.
- In any other phase, follow `.claude/skills/atm-bd-orchestration/SKILL.md`.

## Hexide-bd-lite rules (Rand, 20 Dec 2026)

1. **Two beads per dev.** Every dev, apyr included, holds two assigned beads whenever unblocked beads exist. On each tick, compare each dev's in-progress beads with `bd ready`, and assign until every dev has two or nothing ready is left. Put critical-path beads first in their dev's queue. An in-progress bead from another phase doesn't count toward the two: release it if it is stale.
2. **Devs close their own beads.** A dev merges to the wave branch and closes its own bead and task. Don't hold beads open for lead verification, and don't reopen a dev-closed bead. Wave-end QA and the hexide reviews are the independent verifier.
3. **CI runs once per wave,** on the wave PR. No per-bead PRs and no per-bead CI reruns. Red wave-N CI becomes a wave-N+1 bead.
4. **The next wave starts at freeze.** Cut and dispatch wave N+1 at wave N's freeze. Don't wait for review, triage or the report.
5. **Don't load the long pole.** Add no scope to a bead others are waiting on: new work goes into a new bead in the next wave. When one bead holds the wave, split it across idle devs.

**Why:** in phase j, waves 2 and 4 stalled about 9 hours each. Dev beads were held open for lead verification, j-6 got its own PR and CI, wave 3 waited for wave 2 to end, and three devs sat idle beside ready beads.

Sign GitHub posts `-- run-lead@run`. Agents never merge a PR unless Rand directs it for that PR.
