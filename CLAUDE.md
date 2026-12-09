# Project Instructions for AI Agents

This file provides instructions and context for AI coding agents working on this project.

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:7510c1e2 -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

**Architecture in one line:** issues live in the configured shared Dolt server; `bd dolt push/pull` replicates them through the configured DoltHub remote, independently of the code Git remote. `.beads/metadata.json` selects the database/server mode and `.beads/config.yaml` declares the sync target. `.beads/issues.jsonl` is a passive local export, not the source of truth or wire protocol. See [.beads/README.md](.beads/README.md) for this repository's configuration; ordinary synchronization does not use `bd import`.

## Session Completion

**When ending a work session**, you MUST complete ALL steps below. Work is NOT complete until `git push` succeeds.

**MANDATORY WORKFLOW:**

1. **File issues for remaining work** - Create issues for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **PUSH TO REMOTE** - This is MANDATORY:
   ```bash
   git pull --rebase
   git push
   git status  # MUST show "up to date with origin"
   ```
5. **Clean up** - Clear stashes, prune remote branches
6. **Verify** - All changes committed AND pushed
7. **Hand off** - Provide context for next session

**CRITICAL RULES:**
- Work is NOT complete until `git push` succeeds
- NEVER stop before pushing - that leaves work stranded locally
- NEVER say "ready to push when you are" - YOU must push
- If push fails, resolve and retry until it succeeds
<!-- END BEADS INTEGRATION -->


## Build & Test

_Add your build and test commands here_

```bash
# Example:
# npm install
# npm test
```

## Architecture Overview

_Add a brief overview of your project architecture_

## Conventions & Patterns

_Add your project-specific conventions here_

## Plan Anchor authorization

Read [.sc/plan-anchor/authorization.md](.sc/plan-anchor/authorization.md) before
invoking or delegating Jev reviews. The committed `allow_remote_judge: true`
setting and the recorded human approval cover Phase C plan and development
reviews, including normal PR and concise validation evidence and routine
rechecks. Pass the record's commit and approved payload scope to every leaf
agent; do not ask again for the same authorization across sessions or worktrees.
Only a materially new destination or payload outside that scope, or revocation,
requires a new decision. Respect automatic approval review and report any actual
rejection with the existing authorization reference; never bypass it.

Plan-anchoring work (capture, gate triage, plan fixes, question tuning,
drift review) follows the owner's guidelines in
[.sc/plan-anchor/plan-anchor-repo-guidelines.md](.sc/plan-anchor/plan-anchor-repo-guidelines.md): tighten as
asked, take the stricter reading, never limit consumer choice, and no open
options as work items.

**Sign GitHub posts.** Every GitHub comment, review, PR description and issue comment an agent posts ends with the line `-- <ATM_IDENTITY>@<ATM_TEAM>` (e.g. `-- arch-ai@sc-ai`), because all agents post as randlee.

## Honest Work, No Ceremony (binding on agents and humans)

Goal: working, deployable capability. Process serves it and never becomes the product.

- **Process artifacts** (certificates, ledgers, dashboards, matrices, meta-reports, speculative checks) need four things to exist: a named consumer, the feature it gates, the observed defect class that justifies it, and a deletion condition. Missing any of these → don't create it. Test: if running code branches on it, it's product. If only humans or reports read it, it's process and needs the four things. Writing code just to flip that answer is itself the pathology. Exception: a minimal integrity/recovery control (crash-recovery state, provenance snapshot) that prevents a named evidence-loss or corruption mode.
- **Real code + real tests in the same unit of work.** Forbidden: faked tests, mocks/fixtures presented as live proof, weakened assertions, regenerating goldens to force green, hard-coded success paths, placeholder macros in commits, editing the spec instead of implementing it, narrowing scope while claiming full success.
- **No self-certification.** An independent verifier closes the work, citing evidence at an exact revision. In solo sessions, re-verify by re-running, and state what wasn't independently verified.
- **Typed refusal beats fabrication but is worth less than real capability.** Work that ends only in a refusal stays open and says so.
- **Null results are successes** ("checked X, found no material increment"). Unsupported claims are worse than silence.
- **Metrics** predeclare their denominator and countermetric. Agreement between agents can raise confidence but is never independent evidence. Never silence stderr in commands that produce evidence.
- **Name pathologies when they occur:** gate self-weakening, proof-class inflation, golden regeneration, tolerance widening, suppression-pragma laundering, refusal farming, follow-up laundering. The full catalog and countermeasures are in the `just-say-no-to-process-porn-and-ceremony` skill. Ask the operator for it if you can't find it.

Standing rule (Rand, 2026-12-08): every non-compliant REQ, NFR or ADR record you touch must become Raptor-compatible and judge-jev approved, using judge-jev's req-author to write or repair it.
