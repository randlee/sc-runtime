# Hexide as an atm-bd profile

Hexide runs on atm-bd as a profile, beside the full orchestration and lite. The `atm-bd` subcommands `queues`, `cron` and `console` must all work for a Hexide phase.

Rules for everything on this page (owner, 30 Nov 2026):

- Simple enough that the lead, the architect and a person understand it.
- State lives in beads. No file tracks state.
- No new config files to manage. The software discovers what it can, including the DAG.
- The cron script and the task-close hook are each at most 100 lines.

## Phase file (decided)

`.atm-bd/phase-<x>.toml`, exactly:

```toml
profile = "hexide-swarm"   # or "hexide-lite"; Rand, 30 Nov 2026 13:24 PT
profile_path = ".claude/skills/hexide-swarm/profile.toml"
lead = "<lead identity>"
root = "<p>-phase-<x>"
integration_branch = "integrate/phase-<x>"
repo = "<owner>/<repo>"
```

`profile` selects the orchestration; `profile_path` stays in the phase file (owner, 30 Nov 2026). lite and swarm install side by side.

No `[templates]`, no plan file, no wave or module list.

## What is read from beads (decided)

| Question | Answer from |
|---|---|
| What is ready | `bd ready` |
| Is a module busy | a bead in progress under the module's feature (`bd list --parent <feature> --status in_progress`) |
| Who does a bead | its assignee, set at pour |
| What order | the edges |
| Is the phase over | the root bead is closed |

## Agent names (decided)

A dev agent is named `<level>-<short>-<prefix>`: the level, the module's short name, and the project's bead prefix for uniqueness on the host. The owner's example: `f-types-agt` is the fast agent for module `sc-agent-types` in the project whose beads are `agt-`.

- Every module has a short name (`sc-agent-types` is `types`). Where the short name is recorded is not decided; proposal: on the module's feature bead, so it is read from beads like everything else.
- Level is the bead's difficulty, the vocabulary atm-bd already uses: `fast`, `normal`, `hard`. In a name it is one letter: `f`, `n`, `h`.
- The assignee is set at pour, so a bead can only go to the level it was poured for. To have the same agent do another bead, give that bead the same assignee.
- Names carry no wave: waves are separated in time, and every agent is an ATM roster member with an inbox, so the set of names must stay bounded (three per module).
- Names must be unique on the host, and an agent must be findable from its name: the mapping from name to window and pane is part of the launch step. More than four agents in a window is awkward.

At most one agent works in a module at a time.

Reviewer and architect names: `hex-arch-<wave>` is the owner's; a reviewer name is not decided.

## Agent pool

The difficulty-to-model table already exists in atm-bd and is the source of truth; Hexide adds no table of its own:

`plugins/atm-bd-orchestration/skills/atm-beads/scripts/plan_contract.py` in `randlee/atm-bd-orchestration`, `DIFFICULTY_MODELS` (read at `994b312`):

| Difficulty | Model classes |
|---|---|
| `hard` | fable, opus, astra |
| `normal` | terra, opus, sonnet |
| `fast` | luna, haiku |

A roster member's `model` string matches a class when it contains the class name (`model_matches` in the same file). `difficulty_tiers` allows the difficulty and the one tier above it.

Still proposal:

- The harness is chosen at launch to keep the team balanced across the available harnesses. Default 50/50 Claude and Codex (owner); the ratio is changed when an account is low or out of tokens. Where the ratio is set is not decided. The count is of agents running now, not a file.
- A reviewer takes the opposite harness from the dev whose work it checks.

## Agent lifetime (decided)

An agent is launched when it has a ready bead and shut down, with its session stopped, as soon as it has none. The architect is launched per wave and shut down at the wave's final commit.

## Hooks and cron return commands (decided)

The cron function and the hook functions do not run effects themselves. Each returns a list of ATM commands, and ATM runs them.

## Cron (decided: written for Hexide, at most 100 lines)

Each tick, for each ready bead:

1. Skip it if its module is busy.
2. If its assignee has no running agent, pick harness and model from the pool and launch it.
3. Assign: `atm task assign <assignee> --task-id <bead id>`.

Nothing else. No CI, stack or ordering logic.

## Task-close hook (decided: written for Hexide, at most 100 lines)

On `atm task close` by an agent:

1. **Verify** the bead is closed. If not, reject the close.
2. **Deny** the close if the agent has unread messages or pending acks. Agents do not ack while busy; the close is where it is enforced.
3. **Next:** if another bead is ready for this assignee, assign it.
4. **Otherwise:** clear the agent's inbox (everything in it is now read or acked, so it is clearable), shut the agent down and stop its session.

Before closing its last task, the agent files any issue it knows of as a bead for the architect. There is no separate clean-up task.

State of an agent: launched, assigned, active, closed, then next bead or shutdown.

## Files in the profile

| File | Purpose |
|---|---|
| `profile.toml` | names the cron script and the close hook so the atm-bd cron host finds them |
| cron script | the three steps above |
| close hook | the four steps above |
| `policy.toml` | the profile loader requires it; kept near-empty |
| templates | the assignment message (the brief pointer) and the close messages the loader requires |

None holds state.

## Not verified

- Nothing on this page has been run. The files in the table are not written yet.
- `atm-bd console` and `cron` route a phase file with `profile` through the profile's cron script, and `queues` reads the root from the phase file (read in `atm-bd-orchestration` at `994b312`); none has been run against a Hexide phase.
- How launch and shutdown are expressed, given that cron and hooks return ATM commands only. Launch, roster add, shutdown and state check go through the installed hmux script (used, not copied); the commands are being asked for.
- The launch and stop sequence on herdr, and the name to window and pane mapping.
- The profile loader reads five fixed close templates and a closed set of stage names; whether Hexide can live inside those or needs them opened.
