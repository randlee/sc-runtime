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

## Wave 2: one source of truth, duplication, daemon start, cron surface (after qa.1)

Rand 16:34 PT brought two items back: "daemon start - fix now", "cron public surface (reduce)".

- sc-cron: `cron.w2-events` -> `cron.w2-dups` -> `cron.1` (reduce the public surface; test hooks behind `test-utils`; breaking, so CHANGELOG plus a version bump) -> `cmds.1` (cmds duplicates).
- sc-config: `config.w2-engine` -> `config.w2-dups`.
- sc-runtime: `rt.w2-metrics` (D2 YES: keep `/metrics`, amend REQ-RT-0004/0007) -> `rt.w2-route` (pin the probe) -> `rt.2` (one `DaemonFixture::start_with(builder, cleanup)`; record edit via req-author).
- template: `tmpl.w2-obs` -> `tmpl.w2-ops` (shared constants only) -> `tmpl.w2-minors` (setters stay).
- lead: `lead.w2-facade` (one shared test) and `lead.w2-facts`, after the crate beads.

Every fix bead has a QA check bead under `qa.2`.

## Wave 3: three features, design first (after qa.2)

Rand 16:34 PT: "cron should use sqlite if it is present in config", "second transport. using uds + tcp would be a common pattern. we need to support", "sc-config promise - need to implement".

Each design bead produces a design of a page or less, covering the change, the public items, the records touched and the tests. Arch-ai reviews it and Rand approves it. The build bead is blocked by the design bead, and every new user-visible name goes to Rand.

| Design -> build | What | Findings and records |
|---|---|---|
| `cron.w3-cron-sqlite-design` -> `cron.w3-cron-sqlite` | sc-cron takes its schedule store through a port, from the SQLite store in config, with `sc-runtime-db-sqlite` as the adapter (X1) | hex-cron-store-boundary |
| `rt.w3-transport-dual-design` -> `rt.w3-transport-dual` | the daemon serves UDS and TCP at once, configured as data; timeouts and the body limit become config | hex-transport-extensibility; amends REQ-RT-0001 |
| `config.w3-config-layers-design` -> `config.w3-config-layers` | a public `LayerSource` so products add their own layers | REQ-CFG-0005; ADR-CFG-0004 deferral note |

QA: `qa.3`, then the milestone `run-phase-f-mvp`.

## After every wave

Rand 16:36 PT: quality-mgr QA, plus a hexide review: a fresh background agent with `hexide-review-agent-0.1.0.md`, scoped to the crates the wave changed, at the wave head, with an HTML report. Rand 16:38 PT: the lead screens every finding before it becomes a bead:
- a defect, not a preference;
- it passes the first check;
- it contradicts no ruling and no exception;
- it stays in the wave's crates and scope;
- the smallest fix.

The rest go to the report with a reason. Each wave report gives the counts received, beads and declined.

## Moved out of phase-f (epic `run-later-hexide`)

hex-cron-trigger-port, `later-spawner` (the Spawner port), and D1b (`run-later-hexide.1`). `cron.w1-hooks` is closed and superseded by `cron.1`. Records-schema conformance is `run-e7x0`, outside phase-f.

## Decisions (ruled by Rand, 16:25 PT)

- D1a YES and D1b NO (later). D2 YES (keep `/metrics`). Readiness line: `listening on http://<bound address>`.

## Team

runs: the sc-cron chain. runt: cmds, cfgpy and tmpl. pyr: architect. Dispatch uses `.claude/skills/hexide-lite/templates/dev-assignment.xml.j2`. Devs close with `scripts/hexide-close.py`.

## Checks

- C1: PASS. The phase file has all six keys, and `integrate/phase-f` exists on origin.
- C14: PASS. `qa.1`, `qa.2` and `run-phase-f-mvp` exist, with edges from the work they cover.
