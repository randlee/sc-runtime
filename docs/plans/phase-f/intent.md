# phase-f intent

Status: draft for owner approval. No code starts until Rand approves this plan.

## Owner's words

Rand, 2026-12-01 08:07 PT (via arch-ai):

> sc-runtime move to hexide-lite
> - wrap-up phase-e and merge to develop
> - remaining phase-e issues filed as fix bead on phase-f
> - run-lead to plan hexide-light phase-f (install prototype skill on sc-runtime) to close out hexide review findings and remaining phase-e findings

Also from Rand: "red ci base layer in stack is non-issue."

Standing rule (global CLAUDE.md): "Flaky tests are prohibited by design. Any flaky test identified (one that relies on a race, timing, sleeps, event-loop ordering or load) must be re-designed to be deterministic by driving the logic with controlled inputs."

## Intent

Close out two lists, and nothing else:

1. The Hexide sweep findings of 2026-12-01 (`run-phase-f.hex-*`, hexide-reviewer, 5 slices at `integrate/phase-e` 599836a).
2. The phase-e findings that were open when phase-e closed (`run-phase-f.2` .. `run-phase-f.5`, and `run-phase-f.1`).

The work runs as hexide-lite waves on the existing `run` team. The rules are hexide default 19 and `docs/guidelines/deterministic-tests.md` in randlee/hexide @45e064e.

## Out of scope

New features, new records beyond what a finding requires, and the e-3 release (`run-e-3.release`, held on owner approval).
