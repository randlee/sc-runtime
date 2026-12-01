# phase-f: Hexide findings and lingering flaky-test fixes (hexide-lite fix waves)

Rand, 2026-12-01 11:53 PT: "this should be a very quick plan, it is just a set of bugs identified by hexide agents + some lingering flakey-test work."

Scope: the 2026-12-01 Hexide sweep findings (`run-phase-f.hex-*`) and the flaky-test beads `run-phase-f.2`-`.5`. Each fix bead cites its finding. Phase file `.atm-bd/phase-f.toml` (hexide-lite), integration branch `integrate/phase-f` @ ed33cc3, milestone `run-phase-f-mvp`.

## Wave 1: flaky tests and typed errors

| Fix bead | Finding(s) | Note |
|---|---|---|
| `cron.w1-clock` | run-phase-f.2 (F1, Hexide timing sites, run-c4dv, app-control f10), hex-cron-time (Clock part) | D1. Sources: `fix/e-review-flaky` @ 6a46d69 |
| `cron.w1-errors` -> `cron.w1-tmp` | hex-cron-errors, run-phase-f.3; run-phase-f.4 | wire error ids unchanged, checked by a test |
| `cmds.w1-errors` | hex-cron-errors (sc-cron-commands part) | after `cron.w1-errors` |
| `cfgpy.w1-checks` | run-phase-f.5, run-phase-f.2 F2 | ready now |
| `tmpl.w1-ready` | run-phase-f.2 F3 | proof is the isolated GitHub CI signal job |
| `lead.w1-layer` | hex-layer-record | docs only |

QA: `run-phase-f.qa.1` (light QA incl. flaky-test-qa, plus hexide-reviewer on touched modules).

## Wave 2: one source of truth and duplication (after qa.1)

`cron.w2-events` -> `cron.w2-dups`; `config.w2-engine` (internal part) -> `config.w2-dups`; `rt.w2-metrics` (D2) -> `rt.w2-route`; `tmpl.w2-obs` -> `tmpl.w2-ops` -> `tmpl.w2-minors`; `lead.w2-facade`, `lead.w2-facts`. QA: `run-phase-f.qa.2`, then the milestone.

## Moved out of phase-f (epic `run-later-hexide`)

Design-only, feature, or breaking-change items: hex-cron-trigger-port, hex-transport-extensibility, run-phase-f.1 (daemon readiness line), hex-cron-surface (public-API trim, incl. gating the pub test hooks), hex-cron-store-boundary (rusqlite type in the public contract), hex-runtime-fixture (merging pub `start*` fns), `later-spawner` (the Spawner port part of hex-cron-time), and widening the sc-config `LayerSource` port. `cron.w1-hooks` (test-hooks feature gating) is closed as dropped with hex-cron-surface; `cron.w1-clock` uses `#[cfg(test)]` hooks or the existing `test-utils` feature.

## Decisions for Rand (yes/no)

- **D1** (`dec.d1`): sc-cron reads its deadlines and the hook kill-budget wait through its existing injected Clock. This is a production change with no API change. **Recommend YES.** If NO, `cron.w1-clock` only swaps `std::time::Instant` for `tokio::time::Instant` (amend-A), and the 20 s real-Python budget stays.
- **D2** (`dec.d2`): keep `GET /metrics` and write its record. **Recommend YES.** If NO, `rt.w2-metrics` leaves phase-f and the endpoint's removal is filed for later.

These are how the fixes are done, not decisions: wire error ids stay unchanged, and the isolated CI job is the proof for F3.

## Team

runs: the sc-cron chain. runt: cmds, cfgpy and tmpl. pyr: architect. Dispatch uses `.claude/skills/hexide-lite/templates/dev-assignment.xml.j2`. Devs close with `scripts/hexide-close.py`.

## Checks

- C1: PASS. The phase file has all six keys, and `integrate/phase-f` exists on origin.
- C14: PASS. `qa.1`, `qa.2` and `run-phase-f-mvp` exist, with edges from the work they cover.
