# phase-f plan: Hexide sweep findings and remaining phase-e findings (hexide-lite)

Status: draft for owner approval (run-lead, 2026-12-01). No code starts until Rand approves it.
Intent: [intent.md](intent.md). Anchors: [anchors.md](anchors.md) (proposed, not locked).
Profile: hexide-lite (prototype copy, `.sc/hexide/install-lock.json`). Trunk: `develop` @ ed33cc3 (phase-e merged). Integration branch: `integrate/phase-f`.

## Modules (one feature bead each)

| Feature bead | Module | Paths |
|---|---|---|
| `run-phase-f.cron` | sc-cron | `crates/sc-cron` |
| `run-phase-f.cmds` | sc-cron-commands | `crates/sc-cron-commands` |
| `run-phase-f.config` | sc-config | `crates/sc-config` |
| `run-phase-f.cfgpy` | sc-config-py | `crates/sc-config-py` |
| `run-phase-f.rt` | sc-runtime | `crates/sc-runtime` |
| `run-phase-f.tmpl` | template | `template/`, `tests/integration/generation` |
| lead | workspace root, `boundaries/`, `docs/architecture.md`, CI | (hexide-lite step 6) |

sc-transport, sc-command and sc-runtime-db-sqlite get no work bead unless a decision below assigns one.

## Wave 1: determinism and typed errors (P1/P2 correctness)

| Bead | Module | Closes | Depends on |
|---|---|---|---|
| `run-phase-f.cron.w1-hooks` | sc-cron | test hooks behind a non-default `test-hooks` feature (hex-cron-surface, test-hook part only) | D1 |
| `run-phase-f.cron.w1-clock` | sc-cron | all time through the injected `Clock` incl. `operation.rs` deadlines and `clock::park_for`; tests decide on signals with one hang guard (hex-cron-time, f.2 sc-cron parts: F1, Hexide timing sites, run-c4dv, app-control f10) | w1-hooks, D1 |
| `run-phase-f.cron.w1-errors` | sc-cron | typed `StoreErrorKind` / limit variants instead of message matching (hex-cron-errors, f.3) | w1-clock (same crate chain), D4 |
| `run-phase-f.cron.w1-tmp` | sc-cron | per-test temporary directories (f.4) | w1-errors (chain) |
| `run-phase-f.cmds.w1-errors` | sc-cron-commands | match the typed errors, not context strings or `"CRON.INTERNAL"` text (hex-cron-errors part, f.3) | cron.w1-errors |
| `run-phase-f.cfgpy.w1-checks` | sc-config-py | F2 wheel-check timeouts to the hang guard; pyright provisioned as a declared input, no network fetch under a timer (f.5, f.2 F2) | none |
| `run-phase-f.tmpl.w1-ready` | template | F3 readiness handshake in `tests/integration/generation/test_observability.py` (f.2 F3); isolated-CI signal job must run green | D5 |
| lead | docs | `docs/architecture.md` layer table places sc-cron-commands and sc-config-py (hex-layer-record) | none |

Source to copy for f.2: runt's partial work, `fix/e-review-flaky` @ 6a46d69 (all F1-F3 items except the F1 grace assertion).

## Wave 2: one source of truth, surface and duplication (P2/P4 cleanups)

Poured by the architect after wave 1's QA and Hexide review, from these findings:

- sc-cron: hex-cron-surface (trim; D3), hex-cron-store-boundary, hex-cron-events, hex-cron-duplicates.
- sc-config: hex-config-engine (check ADR-CFG-0004 item 3 first), hex-config-duplicates.
- sc-runtime: hex-runtime-metrics (D2), hex-runtime-route-scrape, hex-runtime-fixture (record edit).
- template: hex-template-observability, hex-template-ops, hex-template-minors.
- lead: hex-boundaries-facade; hex-shared-facts (one bead per crate it names, joined by edges).

## Design only this phase (no code unless the owner rules otherwise)

hex-cron-trigger-port, hex-transport-extensibility (departure by record REQ-RT-0001), run-phase-f.1 (generated daemon readiness line; needs a record). Each gets a decision bead; the architect writes the options.

## Decisions for the owner (decision feature `run-phase-f.dec`)

| Id | Question | Blocks |
|---|---|---|
| D1 | sc-cron production change: route `operation.rs` grace/cutoff deadlines and `clock::park_for` through the injected `Clock` (supersedes the pending phase-e amend-A request). Approving this plan approves D1 unless struck out. | cron.w1-hooks, cron.w1-clock |
| D2 | `GET /metrics` in sc-runtime: delete it, or write the record that states it. User-visible endpoint. | wave-2 rt metrics |
| D3 | sc-cron public-surface trim removes `pub` items (is_identifier, kill_budget, HOOK_PROTOCOL, RunFailureParts, MAX_ENV_*...): breaking API change and version bump. | wave-2 cron surface |
| D4 | Typed errors: plan keeps every wire error id unchanged (only internal matching changes). If any id must change, it comes back to the owner. | cron.w1-errors (only if an id changes) |
| D5 | F3: the readiness change can be proven only in the isolated GitHub CI job. Accept that job as the proof. | tmpl.w1-ready |
| D6 | Trigger port, second transport, daemon readiness line: design only this phase, or plan code. | design items |

## Per wave (hexide-lite)

One worktree per wave cut from the pushed stack top; one open bead per module; devs close with `.claude/skills/hexide-lite/scripts/hexide-close.py`; lead commits unowned files, opens the PR and links the layer; then light QA (quality-mgr, includes flaky-test-qa) and a hexide-reviewer pass on the touched modules, in parallel. Findings become beads for the next wave.

Assignment (existing team): runs (hard) sc-cron chain; runt (terra) sc-cron-commands, sc-config-py, template; pyr architect (no dev work, per owner 2026-11-29); apyr requirements review only.

## Plan checks (hexide-planning step 4.1, by hand: the check script is not written)

| Check | Result |
|---|---|
| C1 phase file | FAIL: `.atm-bd/phase-f.toml` not written; hexide-lite has no cron profile to point at. Fix: write it at approval with `lead = "run-lead"`, `root = "run-phase-f"`, `integration_branch = "integrate/phase-f"` |
| C2 epic | pass: `run-phase-f` |
| C3 intent/anchors | partial: intent written; anchors proposed with verbatim words; not screened, not locked |
| C4-C6 records | not run: no new records planned; record-overlap report not run |
| C7 one feature per module | pass for the six modules above |
| C8 assignee naming | n/a: hexide-lite dispatches to the existing team, not `<level>-<short>-<prefix>` agents |
| C9 signatures | n/a for fix beads (dev-bead rule: no signatures for code already written); new public items: `test-hooks` feature only |
| C10/C11 record citations | not run |
| C12 cross-module edges | pass: cmds.w1-errors -> cron.w1-errors |
| C13 graph | pass if decisions are answered; `bd ready` lists cfgpy.w1-checks with no blocker |
| C14 QA/milestone beads | FAIL: not created; poured at approval |

Independent plan review (hexide-reviewer `scope.kind: plan`, requirement/architecture reviewers) has not run.
