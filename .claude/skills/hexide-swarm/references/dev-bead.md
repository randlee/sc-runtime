# What a dev bead contains

A dev bead holds the brief: exactly what a dev agent is sent. If the code is already written it does not belong in the bead. (Owner, 29 Nov 2026.)

A brief has two halves.

## The common half

The same for every dev agent; it is the Constraints and Execution Steps of `agents/hexide-dev.md`. In short: edit only your module; write to the stated signatures; real code only; copy working code where it exists; keep it small; tests satisfy the records; request a missing lower-module item instead of editing it; wait and retry when another module is mid-edit; close on the proof of completion.

## The per-module half

This is what the bead itself must state:

| Part | Content |
|---|---|
| Worktree | the wave's worktree path and the commit the wave was cut from |
| Module | its name; the paths the agent may edit; everything else is read-only. The bead is a child of the module's feature |
| Assignee | `<level>-<short>-<prefix>` (for example `f-types-agt`), set at pour; the level picks the model |
| Instruction | the owner's words that caused the work, quoted, with their time |
| Records | the requirement and decision ids the work serves; the anchors it must pass |
| Tasks | numbered; each one checkable |
| Signatures | for new public items only: the types, traits and method signatures to write, as code |
| Sources to copy | the files and line ranges of working code to start from |
| Commands | the commands that must pass for this module (the project's check, test and lint commands) |
| Retry limit | how long and how often to wait when another module is mid-edit |
| Report | what the closing result must state |

## Edges

A bead that needs code another bead is writing has an edge to that bead. Edges are the only ordering: there are no hand-written waves inside a wave.

## What changed since run 1

Run 1's common brief said "no git writes". That was wrong: the owner wants to know what was done for each bead, so dev work is committed with the bead id (`commits.md`).

Run 1's brief also told agents to write a notes file. The notes are now the bead's closing result.
