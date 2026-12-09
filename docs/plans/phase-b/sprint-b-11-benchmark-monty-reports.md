---
id: b-11
phase: b
status: complete
closure_type: integration
target_boundary: benchmark
track: cron-monty
wave: 5
branch: sprint/b-11-benchmark-monty-reports
integration_branch: integrate/phase-b-monty
requirements:
  - REQ-CRON-0001
  - REQ-CRON-0003
  - REQ-CRON-0005
  - REQ-RUN-0005
  - NFR-RUN-0005
adrs:
  - ADR-RUN-0002
  - ADR-RUN-0013
  - ADR-RUN-0011
  - ADR-RUN-0015
must_follow: [b-10]
---

# Sprint b-11 — historical Monty benchmark plan

This completed phase-b plan proposed a Monty host-bridge comparison, a
multi-subsystem report layout, and a controlled-host campaign. Its proposed
runner, gate, report paths, and commands were superseded. Git history retains
the detailed original plan; this page does not prescribe a current benchmark
procedure.

The benchmark-run skill is the current operator procedure. NFR-RUN-0101
defines the current SQLite floors, hook latency ceilings, run count, and
error criteria. `release/publish-preflight.toml` configures the benchmark
tag and release evidence check. Current reports live under
`site/reports/benchmark/`.

The historical work concerned `production_bridge`, a `cron_tick` through
`Scheduler::run_due`, `drive_feed`, and
`execute_feed_with_compose_program`, with the host invoking `sc-compose`.
The lab case `monty_host_bridge` exercised a standalone
`MontyRepl::feed_start`; it was a separate artifact. The plan also called
for campaign pages to show the hook source, host resume loop, and CLI argv
beside timings. Those descriptions explain the completed phase-b work, not
the current benchmark acceptance criteria.
