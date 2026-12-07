# Wave lifecycle details

Pour waves early; start and push the layer per `../skills/hexide-bd/SKILL.md` step 2. Parallel work follows `parallel-work.md` rule 9. Split two-crate findings into per-crate beads with an edge.

Use `dev-bead.md` for briefs, including finding and file:line. Phase-unique crate `short` matches `^[a-z]{2,7}$` (about 5 typical); dev names use `<level>-<short>-<prefix>`.

The cron assigns `bd ready` beads (ADR-HXB-0001; dispatch policy: REQ-HXB-0001), with `atm task assign <dev> --task-id <bead> --template <plugin-root>/references/dev-assignment.xml.j2 --vars <vars.json>`. Vars include metadata, `task_id`, `phase_lead`, and `retry_limit` (e.g. "10 tries, 1 minute apart"). Background agents never write beads or ATM; the dev claims and starts its bead and closes subtask children per rule 9.

Commit, close and report per `dev-assignment.xml.j2` and `../agents/hexide-bd-dev.md`; status: `scripts-needed.md`.

Requests for lower modules go to the lead and architect; never edit a lower module (`requests.md`). After dev, the lead commits unowned workspace root files, `Cargo.lock`, boundaries and CI; the lead opens and links the layer PR from a clean worktree (`sc-gh-stack`); freeze without waiting for CI; red CI becomes a wave N+1 bead. QA covers each bead against its finding, lint, tests and task completion; `hexide-bd-reviewer` reviews touched modules in parallel. File findings as beads and send both results to the architect for the next wave.

## Phase landing

After a clean FINAL/fix-only wave, pour LandStack blocked by that wave, phase review blocked by LandStack, post-mortem blocked by review, and LandPhase blocked by review and post-mortem. Lead executes LandStack (`gh stack merge` to `integrate/phase-<x>`), then conservative phase review. Lead assigns quality-mgr the post-mortem. Fix findings on integration; block LandPhase on conservative re-review. After review and post-mortem close, lead executes LandPhase (integration to plan base, `develop` by default). The final phase-end step is to run `atm-bd stop --phase <phase>` from the repository root.
