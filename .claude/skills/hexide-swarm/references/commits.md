# Commits on a shared worktree

## Rules (owner, 29 Nov 2026)

1. Every dev agent's contribution is committed with its bead id, so the history answers "what was done for this bead".
2. The wave's architect is responsible for the final commit: the wave ends with a clean worktree that builds.
3. Anything left over inside a module is the architect's call: commit it, discard it, or deploy a fix agent.

## Why it is hard

A worktree has one index and one index lock. Two agents committing at once can fail on the lock, and a plain commit takes whatever is staged, including another agent's files.

## The dev commit (proposal, not yet run)

The dev agent makes it, as a step of its bead:

1. Run the bead's commands for the bead's module. All pass.
2. Commit only paths inside the module (`git commit --only -- <module path>`), which ignores anything another agent has staged. If the index lock is held, wait and retry.
3. Message: first line `<bead id>: <bead title>`; trailer `Bead: <bead id>`.
4. Close the bead with the commit id, then close the ATM task. The close hook verifies the bead is closed (`atm-bd-profile.md`).

One agent per module at a time means no two agents commit the same path. An edit outside the agent's module is never committed by it; it becomes a leftover.

## The architect's final commit (proposal, not yet built)

It covers the paths no module owns: workspace root files (for a Rust workspace, the root manifest and lock file, which any agent's build rewrites), boundary files, CI files.

The check before it:

- every dev bead of the wave is closed with a commit id;
- the dirty paths are listed and split into "owned by no module" and "inside module X, left by bead Y";
- the architect makes and records the call on each leftover;
- the workspace builds and passes the wave's checks.

Then the commit, with the wave id, and the worktree status prints nothing. Intermediate dev commits need not build; the wave's final commit must.

## Builds

Agents building at once contend for the build directory. Builds and tests are coordinated: one at a time per worktree. Giving an agent its own worktree or build directory also works and costs more processor time and disk.
