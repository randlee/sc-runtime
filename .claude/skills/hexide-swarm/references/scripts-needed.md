# What is still to be written

None of this is written. The skills and agents were written first, from run 1's data and notes. Until a piece exists, the step that names it is done by hand and the result must say so. No placeholder ships.

Each row names its consumer; a piece with no consumer is not built. The cron script and the close hook are each at most 100 lines, checked by a test.

## To reach a first test

| # | Piece | Does | Consumer |
|---|---|---|---|
| N1 | `profile.toml`, `policy.toml` | Make Hexide loadable as an atm-bd profile | `atm-bd cron`, `console` |
| N2 | Cron script | Ready bead: skip if module busy, launch the assignee if not running, assign | the atm-bd cron host |
| N3 | Task-close hook | Verify bead closed; deny on unread or pending acks; assign next or clear inbox and shut down | `atm task close` |
| N4 | Launch and stop | Start an agent by name on a harness and model from the pool, add it to the roster if missing, check its state, stop it and its session, through the installed hmux script | N2, N3 |
| N5 | Harness ratio | Where the Claude/Codex ratio is set. The difficulty-to-model table already exists in atm-bd (`plan_contract.py`, `DIFFICULTY_MODELS`) | N4 |
| N6 | Templates | The assignment message and the close messages the loader requires | N2, N3 |
| N7 | Pour | Dev beads under each module's feature with assignee, edges, the wave's QA and report beads | the planner (wave 1), `hexide-architect` (later waves) |

See `atm-bd-profile.md` for the design of N1 to N6.

## After a first test

| # | Piece | Does | Consumer |
|---|---|---|---|
| L1 | Plan checks | The checks of `hexide-planning/references/plan-checks.md` | `hexide-planning`, step 4 |
| L2 | Request helper | Request bead in the lower module, follow-up bead and edge; refuses a non-lower target | `hexide-dev`, step 5 |
| L3 | Final-commit check | Dirty paths split by owner; build and clean check after the architect's calls | `hexide-architect`, step 6 |
| L4 | Build queue | One build or test at a time per worktree | `hexide-dev` |
| L5 | Architect start | Launch `hex-arch-<wave>`; on restart point it at the wave in progress | the planner, the lead |

## Dropped since the first draft

- A separate proof-of-completion script: the dev's own close steps plus the close hook cover it.
- A module map file: the module is the bead's feature; its paths and commands are in the bead.
