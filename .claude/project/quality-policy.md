# Repository Quality Policy

This file contains repository-specific QA policy. Reusable agents and skills
must read this file rather than embedding repository names, commands,
interfaces, approval authorities, or temporary architectural exceptions in
their own prompts.

## Repository Baseline

- Default comparison branch: `develop`
- Requirements index: `docs/requirements.md`
- Architecture index: `docs/architecture.md`
- Framework charter (multi-consumer posture): `docs/framework-charter.md`
- Project plan: `docs/project-plan.md`
- Team protocol: `docs/team-protocol.md`
- Crate docs: `docs/<crate>/requirements.md` and
  `docs/<crate>/architecture.md`
- Developer roster: `docs/development/developer-roster.md`

## Reviewer Policy

- Initial implementation review: `req-qa`, `arch-qa`,
  `extensibility-qa`, `ruthless-boundary-qa`, `rust-qa-agent`,
  `rust-best-practices-agent`, and `rust-service-hardening-agent`
- Fix verification: `req-qa`, `arch-qa`, and `rust-qa-agent`; dispatch an
  additional reviewer only when rechecking a carry-forward finding owned by
  that reviewer
- Plan review QA-1: `req-qa`, `arch-qa`, `extensibility-qa`,
  `ruthless-boundary-qa`, `rust-best-practices-agent`,
  `rust-service-hardening-agent`, and `ceremony-qa`
- Plan review QA-2 and later: `req-qa` and `arch-qa` scoped to the
  dispatched findings; dispatch another reviewer only when rechecking a
  carry-forward finding it owns. Plan QA is capped at 3 rounds
  (`plan_qa_cycle_limit`); a round that leaves only minor findings reports
  `PASS — minor fixes required, no re-QA`
- `extensibility-qa` in every QA round, sprint or plan: open-ended in the
  first round, and in QA-2 and later scope-locked to its own carried
  findings plus the round's fix diff whenever that diff changes a public
  API or a consumer-facing record, or removes an option or capability
  (owner directive 2026-11-22: extensibility is consulted in every round,
  so cuts made to simplify are checked against named consumers)
- `ceremony-finding-screen`: every sprint or plan QA round that has
  findings, over all of them, before the report is posted
- `blastr`: every sprint or plan QA round that has blocking or important
  findings, over those findings, after the primary reviewers return; its
  blast-radius triage is a separate report section and recommends only.
  Consumer: the lead's fix-or-loosen triage. Defect class: over-specified
  requirements growing through QA (PR #154: 4 records grew to 11). Retire it
  if two consecutive phases show no `fix-smaller` or `escalate-record-change`
  verdict the lead adopted.
- Phase-end review: the initial implementation set plus `flaky-test-qa`
- Run `flaky-test-qa` earlier when tests changed or instability is suspected
- Run `schema-reviewer` only when the governed-interface section below names
  an interface relevant to the assigned scope
- Every QA round, plan or sprint, requires an open PR; the rendered report
  is posted to it every round

## Release and publishing

- **Kit:** [sc-publish](https://github.com/randlee/sc-publish), vendored per
  `release/sc-publish-pin.toml` and `docs/development/sc-publish.md`.
- **Channels (Phase A):** GitHub Releases + **crates.io** for the four library
  crates; no optional package-manager channels until declared in
  `release/sc-publish-consumer-input.json`.
- **Do not** maintain a hand-written root `release.yml` that diverges from the
  kit; sync via `install.py` after input or pin changes.
- **Cursor phase-end:** `/cursor-publish` after the last sprint merges to
  `main` (see `.cursor/skills/cursor-orchestration/SKILL.md`).

## Validation Policy

Tests must use causal synchronization and retain ownership of their processes,
tasks, and cleanup until physical completion. Unbounded waits and correctness
assertions based on scheduling races are prohibited. A test that can hang or
race must be redesigned; retries, skips, serialization, or increased timeouts
are not fixes. Bounded failure guards may detect a failed handshake or cleanup,
but must report failure accurately and reclaim the owned work.

**Phase B implementation (waves 1–3, `integrate/phase-b` → `develop`):**
phase-end artifact command is `just lint && just test` on the integration PR
head commit. `quality-mgr` treats GitHub Actions check **`just lint and just
test`** on that commit as the delegated execution proof; the enforcer must not
report PASS until that job is `SUCCESS`.

Later phases replace or extend this section when their integration PR opens.
Sprint-level QA may use narrower commands; phase-end QA requires the block
above for Phase B close.

## Repository layout (reviewer expectations)

Reviewers must read this section before treating missing paths as defects.
Early Phase A work may exist only as plans and bootstrap lint files.

| Path | When required |
| --- | --- |
| `docs/requirements.md`, `docs/architecture.md` | Every review |
| `docs/project-plan.md` | When present; not required before first phase plan lands |
| `docs/plans/phase-<phase>/`, or for a phase planned in beads the plan file `docs/plan/phase-<phase>.jsonl` (sprints are beads; no sprint markdown) | Plan and sprint reviews for that phase |
| `docs/<crate>/requirements.md`, `docs/<crate>/architecture.md` | Sprint owns or references that crate |
| `crates/<crate>/` | Sprint deliverable includes that crate |
| `boundaries/<crate>/*.toml` | Sprint deliverable includes boundary manifests (see below) |
| Root `Cargo.toml` workspace | Maintainer workspace sprints (Phase A a-5 onward) |

Absent paths that this table marks as not yet required are **not** Blocking
in `doc_review` or pre-implementation sprints.

## Boundary Enforcement

**Product:** sc-lint at the minimum version REQ-RUN-0307 states (`minimum_version` in root `sc-lint.toml`).

**Local integration:** `sc-lint init --just` manages `justfile`, `sc-lint.toml`,
and `.sc-lint/bootstrap.py`. First use on a clean checkout: `just setup`.

| Check | Command |
| --- | --- |
| Full maintainer lint (after workspace exists) | `just lint full` or `just lint` |
| Boundary + line counts only (early sprints) | `just lint gates` |
| Boundary analyzer directly | `sc-lint lint sc-boundary --root . --config sc-lint.toml` |

**Manifest paths:** `boundaries/<crate>/*.toml` for `sc-config`, `sc-transport`,
`sc-command`, and `sc-runtime` (see `boundaries/README.md`).

**Generated projects:** template ships the consumer contract (`sc-lint.toml`,
`.sc-lint/bootstrap.py`, public `setup`/`lint`/`test`/`upgrade`); fixture CI
runs `just setup && just lint` (sprint a-6).

Boundary relaxation until manifests exist: lead ruling -> ADR -> manifest update.

## Plan Naming

One convention for every phase. Everything is lower case.

| Thing | Form | Example |
|---|---|---|
| Phase id | next unused single letter, lower case | `c` |
| Sprint id | `<phase>-<n>`, `n` from 1 | `c-4` |
| Plan directory | `docs/plans/phase-<phase>/` | `docs/plans/phase-c/` |
| Phase plan | `docs/plans/phase-<phase>/phase-<phase>-plan.md` | `phase-c-plan.md` |
| Sprint doc | `docs/plans/phase-<phase>/sprint-<phase>-<n>-<slug>.md` | `sprint-c-4-runtime-ecosystem-release.md` |
| Plan branch | `plan/phase-<phase>`, PR to `develop` | `plan/phase-c` |
| Plan amendment branch | `plan/phase-<phase>-<slug>`, PR to `develop` | `plan/phase-b-monty-extension` |
| Phase branch | `integrate/phase-<phase>`, cut from `develop` | `integrate/phase-c` |
| Phase track branch | `integrate/phase-<phase>-<track>`, cut from the phase branch; sprint PRs target it | `integrate/phase-b-monty` |
| Sprint branch | `sprint/<phase>-<n>-<slug>` | `sprint/c-4-runtime-ecosystem-release` |
| Fix layer | `fix/<phase>-<n>-<slug>`; phase-level: `fix/<phase>-<slug>` | `fix/c-4-qa1` |

hexide-bd-lite phases override the sprint rows: sprints are bead ids `<root>.waves-wave_<w>.<short>` titled `<phase>-<n>: <title>` (n unique per phase); every sprint lands on the phase branch `integrate/phase-<phase>` (its pr_target) as part of one wave layer, with no sprint branch or sprint doc; the plan file is `plans/phase-<phase>/phase-<phase>.beads.jsonl` (run-lead accepted, phase-l plan hardening 2026-12-24).

- Phase plans never live outside `docs/plans/phase-<phase>/`.
- Every sprint declares its branch in `.sprints/` (`triage:branch`). Tools
  read the declared branch and never infer it from a file name.

## Governed Interfaces

No governed interface policy is currently defined. Until this section names
an interface, its compatibility rule, evidence paths, and approval authority,
`schema-reviewer` returns `SKIPPED`.

## Repository Exceptions

Phase ids progress as sequential single letters: `a`, `b`, `c`, then the next
unused letter. A phase uses its declared identifier consistently across its
plan paths, branch names, sprint identifiers, triage records, and QA evidence.

The sole generated-policy exception is ADR-RUN-0005/REQ-RUN-0307: fresh
configuration-derived selected application crate/edge inventory, consumer-owned
after setup. No copied maintainer manifests or lint rules. Execution receipts
prove all three analyzers ran; a configured TOML row alone is insufficient.

Repeated native `sc-lint init --just` after customized SDK files must succeed
and preserve consumer bytes. Regression coverage uses the sc-lint product pin at the version REQ-RUN-0307
states and proves all three analyzer/profile paths and the external policy remain
intact.
