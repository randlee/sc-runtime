# phase-f: Hexide findings and lingering flaky-test fixes (hexide-lite fix waves)

Rand, 2026-12-01 11:53 PT: "this should be a very quick plan, it is just a set of bugs identified by hexide agents + some lingering flakey-test work."

Scope: the 2026-12-01 Hexide sweep findings (`run-phase-f.hex-*`) and the flaky-test beads `run-phase-f.2`-`.5`. Each fix bead cites its finding. Phase file `.atm-bd/phase-f.toml` (hexide-lite), integration branch `integrate/phase-f` @ ed33cc3, milestone `run-phase-f-mvp`.

## Wave 1: flaky tests and typed errors

| Fix bead | Finding(s) | Note |
|---|---|---|
| `cron.w1-clock` | run-phase-f.2 F1 (sc-cron), hex-cron-time (Clock part) | D1a only: hook kill-budget wait through the Clock. Test signals only behind `#[cfg(test)]` or `test-utils` |
| `rt.1` | run-phase-f.2 F1 (sc-runtime) | no paused clock over real I/O; one HANG_GUARD; REQ-RT-0005 criteria wording |
| `cron.w1-errors` | hex-cron-errors, run-phase-f.3 | private marker, no new `CronError` variant; feed timeout classified by sc-cron's own deadline |
| `cmds.w1-errors` | hex-cron-errors (sc-cron-commands part) | after `cron.w1-errors`; wire ids pinned by a test |
| `cfgpy.w1-checks` | run-phase-f.5, run-phase-f.2 F2 | pinned pyright artifact, installed in an untimed stage |
| `run-phase-f.1` -> `tmpl.w1-ready` | run-phase-f.2 F3 | the daemon prints one readiness line from `on_bound`; the test waits for it |
| `lead.w1-layer` | hex-layer-record | docs only |

`cron.w1-tmp` and `run-phase-f.4` closed as null results: no `/tmp` path in crates at ed33cc3.

QA: `run-phase-f.qa.1`.

## Wave 2: one source of truth and duplication (after qa.1)

`cron.w2-events` -> `cron.w2-dups` -> `cmds.1`; `config.w2-engine` -> `config.w2-dups`; `rt.w2-metrics` (D2) -> `rt.w2-route` (pin the probe); `tmpl.w2-obs` -> `tmpl.w2-ops` (shared constants only) -> `tmpl.w2-minors` (setters stay); `lead.w2-facade` (one shared test) and `lead.w2-facts` after the crate beads. QA: `run-phase-f.qa.2`, then the milestone.

## Moved out of phase-f (epic `run-later-hexide`)

Design-only, feature, or breaking-change items: hex-cron-trigger-port, hex-transport-extensibility, hex-cron-surface, hex-cron-store-boundary, hex-runtime-fixture, `later-spawner`, and widening the sc-config `LayerSource` port. `cron.w1-hooks` (test-hooks feature gating) is closed as dropped with hex-cron-surface. Records schema conformance is `run-e7x0`, outside phase-f.

## Decisions for Rand (yes/no)

- **D1b:** route the sc-cron stop-domain deadlines through the injected Clock. That needs REQ-CRON-0020 and ADR-RUN-0018 amended. **Recommend NO for phase-f**, filed for later. D1a, the hook kill-budget wait, is already approved.
- **D2:** keep `GET /metrics`, amend REQ-RT-0004 and REQ-RT-0007, and cite NFR-RT-0001. **Recommend YES.** If NO, the endpoint is deleted in `rt.w2-metrics`.

Rulings: arch-ai 01M8SXKQHX174P6NQ5F4V3WQQ0. Reviews: hexide-reviewer (C4, C6, C12) and quality-mgr (C9, C10, changes); their findings are on the beads.

## Team

runs: the sc-cron chain. runt: cmds, cfgpy and tmpl. pyr: architect. Dispatch uses `.claude/skills/hexide-lite/templates/dev-assignment.xml.j2`. Devs close with `scripts/hexide-close.py`.

## Checks

- C1: PASS. The phase file has all six keys, and `integrate/phase-f` exists on origin.
- C14: PASS. `qa.1`, `qa.2` and `run-phase-f-mvp` exist, with edges from the work they cover.
