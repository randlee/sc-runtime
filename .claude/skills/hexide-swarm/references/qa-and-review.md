# Proof of completion, QA and review

All rows are the owner's statements of 29 Nov 2026 unless marked proposal.

| Topic | Rule |
|---|---|
| Proof of completion | The dev's own closing steps (commands pass, commit with the bead id, bead closed) checked by the task-close hook. Not a bead and not a separate agent |
| QA per task | None |
| When QA starts | When all of the wave's dev is complete. QA beads are poured with the wave, with edges from the dev beads, so `bd ready` starts them |
| Light QA (early waves) | Lint results, test results, and whether each agent completed its assigned task |
| Full QA (at the milestone) | The project's existing full QA: like a dev-QA run or the phase-ending review |
| On every QA | The ceremony screen and the blast-radius triage run on the findings before anything is fixed |
| Hexide review | Every wave. Reviewers cover the boundaries under development unless a larger scope is assigned |
| How many reviewers | One per active vertical slice, plus a cross-cutting reviewer when a dependency edge or public port changes (proposal) |
| Reports | Beads |
| Architect | Runs beside QA and takes findings as they are filed |
| mvp-done | Declared when all QA fixes are verified |
| After mvp-done | Hexide and simplify loops with QA spot checks; end-to-end tests |
| End-to-end tests | After mvp-done, not before: too early, they slow the phase |
| Tests | Written to satisfy requirements. QA flags code without tests. Do not encourage more |
| Repeated findings | No fingerprinting. If needed, look at the files changed most often in the history |
| Phase end | The phase-ending review |

## Keeping the system in balance

QA adds; something must remove. Every QA finding passes the ceremony screen (is this a real defect, or process?) and the blast-radius triage (fix as prescribed, fix smaller, or escalate as a record change). The Hexide review and, after mvp-done, `hexide-simplify` push toward less code. A fix that adds an undocumented feature is itself a finding.

## The reviewers named for the planning loop

The Hexide reviewer, the project's requirement reviewer, its architecture reviewer, and possibly its boundary reviewer.
