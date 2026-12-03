# Naming: what lands where

`<p>` is the project's bead prefix, `<x>` the phase letter or name, `<repo>` the repository directory.

Status column: **existing** = already the convention in the first project that ran this process (sc-agent); **owner** = stated by the owner; **proposal** = not decided.

| Thing | Name | Status |
|---|---|---|
| Phase epic | id `<p>-phase-<x>`, title `phase-<x>: <one line>` | existing |
| Plan branch / worktree | `plan/phase-<x>` / `<repo>-worktrees/plan/phase-<x>`, off the trunk | owner |
| Integration branch / worktree | `integrate/phase-<x>` / `<repo>-worktrees/integrate/phase-<x>`, off the trunk or the branch named in planning | owner |
| Phase file | `.atm-bd/phase-<x>.toml` with `profile = "hexide"`; its six keys are in `hexide-swarm/references/atm-bd-profile.md` | owner |
| Intent, anchors | `docs/plans/phase-<x>/intent.md`, `anchors.json`, `anchors.md`; anchors are `ANC-nnn` | existing |
| Records | `docs/<module>/requirements/`, `docs/<module>/adr/`; cross-module records in `docs/requirements/`, `docs/adr/` | existing |
| Module boundaries | `boundaries/<module>/<module>.toml` | existing |
| Feature for one module | `<p>-<x>-<module>`, title `<x>: <module>` | proposal |
| Work bead in a module | `<p>-<x>-<module>.<n>`, title `<x> <module>: <deliverable>` | proposal |
| A wave's QA bead | `<p>-<x>-qa.<wave>` | proposal |
| A review report | `<p>-<x>-report.<wave>.<reviewer>` | proposal |
| Decision feature | `<p>-<x>-decisions`; each decision bead is filed under it | owner (the feature); proposal (the id) |
| Milestone | `<p>-<x>-mvp`, blocked by every QA fix bead | proposal |
| Wave-0 (scratch) branch | `scratch/phase-<x>`, the first layer of the stack on the integration branch | as run |
| A wave's branch / worktree | `scratch/phase-<x>-<wave>`, one worktree per wave; a matching worktree in each other repository the wave touches | owner (one per wave); as run (the name) |
| Wave architect | teammate name `hex-arch-<wave>` | owner |
| Dev agent, and a dev bead's assignee set at pour | `<level>-<short>-<prefix>`, for example `f-types-agt` (fast, module `sc-agent-types`, prefix `agt`); level letter `f`, `n` or `h`; no wave in the name | owner |
| Module short name | one per module (`sc-agent-types` is `types`) | owner; where it is recorded is open |
| ATM task id | the bead id | existing |
| Dev commit | first line `<bead id>: <bead title>`, trailer `Bead: <bead id>` | proposal |
