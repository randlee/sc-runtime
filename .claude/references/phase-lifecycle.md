# Phase lifecycle

Owner: Rand, 5 Dec 2026. The same for hexide-bd-lite and hexide-bd-swarm; the modes differ only in roster (`skills/hexide-bd/SKILL.md`). Paths are under `plugins/hexide-bd/`. Rows marked (#131) or (#134) describe those PRs' shipped state, which this doc lands with. **GAP** marks a step with no shipped formula, prompt or command today.

"There should beads for all reviews/triage poured as part of plan." (Rand)

## Plan

| # | Step (Rand) | Owner | Formula / prompt | Command |
|---|---|---|---|---|
| 1 | Plan | lead + `hexide-bd-planner` | `skills/hexide-bd-planning/SKILL.md`; phase file from `references/phase.toml.j2` | `sc-compose` renders `.atm-bd/phase-<x>.toml` |
| 1a | Pour every wave | lead | `formulas/hexide-wave.formula.toml.j2`: one `stage:dev` bead per item, assignee, `phase-<x>` label, metadata phase, wave, branch, worktree, base_commit | `atm_bd.compose("pour", ...)` |
| 1b | Pour every wave's review + triage | lead | `formulas/hexide-wave-end.formula.toml.j2`: `hexide_wave_review_<n>` (stage:review, reviewer), `quality_wave_review` (stage:qa, quality-mgr), `hexide_wave_triage` (architect, needs both) | `atm_bd.compose("attach", ...)` |
| 1c | Pour phase-end beads | lead | **GAP**: no formula for land stack, phase-end review, post-mortem, architect final review | none |
| 2 | Plan hardening, with QA review and validation | QA + plan reviewers | `skills/hexide-bd-planning/references/plan-checks.md` | none |
| 3 | Plan docs merge to `develop` | lead | `skills/hexide-bd-planning/references/start-and-transition.md` | `gh pr merge` |

## Waves

| # | Step (Rand) | Owner | Formula / prompt | Command / message |
|---|---|---|---|---|
| 4 | `atm-bd start --phase <x>` | lead | registers `task.close`, `task.assign` (#131), `task.start` hooks and the skill's `scripts/cron.py` (#134, every minute) | `atm-bd start --phase <x>` |
| 5a | Dev work | dev | prompt `references/dev-assignment.xml.j2` | cron: `task.assign` to the bead's assignee; dev: `atm task start <id>`, then `atm task close <id> completed` |
| 5b | Wave-end review | `hexide-bd-reviewer` + quality-mgr | prompts `references/review-assignment.xml.j2`, `references/quality-wave-review-assignment.xml.j2` | cron `task.assign` when the wave's dev beads close |
| 5c | Triage (pour fix beads) | `hexide-bd-architect` | prompt `references/architect-triage-assignment.xml.j2`; fixes poured with `hexide-wave.formula` into the next wave | cron `task.assign` when both reviews close |
| 6 | Fix all findings | dev | as 5a | as 5a |

"Declined finding is closed with reason. Findings with fix have reference or edge to fix." (Rand)

Every close goes through the `task.close` hook (`diagrams/dev-fix-close.yaml`; `diagrams/qa-close.yaml`, #134, draft). Accept returns `task.close` + `cron.trigger` (`atm cron trigger --phase <x>`). Rejects reply to the closing agent: BEAD_NOT_CLOSED, INBOX_NOT_CLEAR, BEAD_STILL_CLAIMED; QA close adds FINDINGS_NOT_POURED (#134).

**GAP (#134):** the simple cron's `task.assign` sends an empty message; it does not pick the prompt by stage. The old `phase_cron_impl` (deleted in #134) picked it from its template map.

## Land

| # | Step (Rand) | Owner | Formula / prompt | Command |
|---|---|---|---|---|
| 7 | Land stack | lead | prompt `references/land-assignment.xml.j2` | per `land-assignment.xml.j2` |
| 8 | PR to `develop` (or base) | lead | none | **GAP**: no shipped instruction |
| 9 | Phase-end review + post-mortem + architect final review | QA, quality-mgr, `hexide-bd-architect` | **GAP**: no prompts for post-mortem or final review (copy responsibilities from sc-agent `.claude/skills/atm-bd-orchestration/references/post-mortem.md`) | cron `task.assign` |
| 10 | Fixes | dev | as 5a | as 5a |
| 11 | Complete the PR to `develop` | lead | none | **GAP**: no shipped instruction |
| 12 | `atm-bd stop --phase <x>` | lead | unregisters hooks and cron | `atm-bd stop --phase <x>` |

"Post-mortem verifies every finding has fix that landed (or finding was rejected with reason)." (Rand)
"Cron stops only at `atm-bd stop --phase <x>`" (Rand, 15:34, phaseprofile-design.md).
