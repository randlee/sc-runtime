# Durable Jev review authorization

The repository's committed `.sc/plan-anchor/settings.yaml` already sets
`allow_remote_judge: true`. This record preserves the user's scope and approval
provenance for delegated reviews; it contains no credentials and does not change
the settings schema.

## Approved scope

The user authorizes, through TypeSafe Jev at
`POST https://api.typesafe.ai/v1/systemone`, including ordinary rechecks after fixes:

- sc-runtime Phase C plan and development-anchor reviews for sprints C1–C6
  (original approval, below);
- for every later sc-runtime phase, starting with phase-j: anchor screening and
  tuning, plan and development-anchor reviews, and judge-jev quality and
  cross-record judging of REQ, NFR and ADR records (extension, below).

Permitted review content:

- The owning sprint plan and approved anchor statements and scopes.
- Anchor candidates: statements, the user's verbatim quotes, and scopes.
- REQ, NFR and ADR record text, and the definitions files attached to them.
- Normal delivery reports and PR titles and descriptions.
- Changed-file names and counts, without full diffs.
- Concise test, build and lint validation summaries.

Full source files, full code diffs, raw diagnostic logs and credentials are
outside this authorization. Keep authentication in the existing credential
provider; never include its values in review inputs, records or reports.

This approval persists across sessions, worktrees and delegated agents. Routine
reviews and rechecks within this scope use this existing approval rather than
requesting consent again. A materially new destination or payload outside this
scope, or an explicit user revocation, requires a new decision.

## Human provenance

Earlier plan-review approval in this conversation was:

> Approve Phase C reviews via Jev/TypeSafe

On November 5, 2026, the user answered the development-evidence approval question
`request_user_input_async / call_e7RY4mx1BXJ5RTRXJsBV468B / item 0`.

The question specified:

> may I send the C1–C6 sprint plans, approved anchors, normal PR descriptions,
> changed-file names/counts, and concise validation summaries to Jev/TypeSafe
> (api.typesafe.ai)? This covers rechecks after fixes. No source files, full
> diffs, raw logs, or credentials.

The user's answer was:

> Approve Phase C development evidence via Jev/TypeSafe

The user then instructed that this approval be committed to the repository so
previously granted authorization does not become a repeated blocking question.

### Extension to every later phase (2026-12-19)

Asked whether phase-j records, anchors and plan beads (the same kind of payload as
Phase C, with no source files or diffs) may be sent to Jev/TypeSafe, the user
answered:

> 1 yes, this must be committed on pr so I newver need to answer again

This extension covers every sc-runtime phase after Phase C. It needs no new
decision per phase; only a materially new destination or payload, or revocation,
does.

## Delegation and approval review

Before invoking a Plan Anchor gate, the orchestrator reads this record and the
committed settings, cites the authorization record's Git commit in the delegated
request, and includes the permitted payload scope and human approval reference
in the leaf agent's context. A worktree that predates the record can read the
committed record from its current integration target without changing its
qualified source revision.

Do not replace this authorization with an agent's unsupported claim of consent.
Respect automatic approval review: if an action is rejected, report the exact
action and reason with this authorization reference so the parent can resolve
the context. Do not bypass a rejection through another route or indirect
execution.

## Phase C calibration approval — November 6, 2026

The user additionally approves Phase C question calibration and subsequent tuning
and rechecks for C1–C6 through the same endpoint,
`POST https://api.typesafe.ai/v1/systemone`. This extends the approved payload
class to approved anchor text, candidate questions, and fictional pass/fail,
boundary and evidence cases. The prepared C5 batch contains 90 requests pinned
to Jev 1.14.0. The approval covers subsequent Phase C batches and rechecks of
this same payload class; it is not limited to that first batch and must not
be requested again per batch, session, worktree or delegated agent.

Source files, full diffs, raw logs, credentials and private Beads data remain
outside this approval. Existing ordinary plan and development-review consent
above remains in force. Authentication stays in the existing credential provider.
This export approval does not adopt a question bundle, alter approved fixture
meanings, certify a gate or authorize publication. Independent tuning, frozen
expectations and all normal verification remain required.

Direct human provenance is `request_user_input_async`,
`call_xkFLs3bj2zJVxVUjG6u9Lo1o`, item 2. The user answered:

> Approve Phase C calibration exports and rechecks

The exact question and all three approved decisions, including the C1 stage
fixtures and narrow Python scratch dependency exception, are recorded in
[the approval receipt](../../docs/plans/phase-c/reviews/authority-approvals/phase-c-stage-policy-and-calibration-approved-2026-11-06.json).
The receipt preserves proposal digests and scope. Delegate with this committed
record and the actual human approval provenance. Respect automatic approval
review; this approval resolves the earlier expanded-payload scope gap without
changing destination or bypassing review.

## Record-quality approval (all records) — November 29, 2026

The user additionally approves judging the repository's requirement and
decision records through the same endpoint,
`POST https://api.typesafe.ai/v1/systemone`, with judge-jev and plan-anchor.

Permitted content: the text of every REQ, NFR and ADR record under `docs/`,
the question trees and definitions those skills send with a record, candidate
rewordings of a record, and approved anchor statements. The approval covers the
first whole-corpus run and every later recheck, in any phase; it is not limited
to Phase C or Phase E and must not be requested again per run, session,
worktree or delegated agent.

Source files, full diffs, raw logs, credentials and private Beads data remain
outside this approval. Authentication stays in the existing credential
provider. A Jev pass is a writing-quality result; it does not ratify a
Proposed record or change what a record requires.

Human provenance: on November 29, 2026 the user wrote, in the session of
`pyr@run`:

> We should work on full plan-anchor + judge-jev quality of all records.

The agent then asked:

> May I send the text of all REQ, NFR and ADR records in `docs/` to Jev
> (api.typesafe.ai) for judging and rechecks, with no source code, diffs,
> logs or credentials?

The user answered:

> Yes, never approved.  Make sure info is committed pr to develop

The agent reads "never approved" as: this content had not been approved
before. The answer "Yes" is the approval.
