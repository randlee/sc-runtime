# benchmark-monty (retired, raw files only)

These are the raw campaign files from phase B, sprint b-11
([sprint plan](../../../docs/plans/phase-b/sprint-b-11-benchmark-monty-reports.md)).
This benchmark is no longer run. The hook benchmark supersedes it, and it is
not part of the benchmark report site.

They were acquired with `just --justfile scripts/benchmark/justfile benchmark monty`
on the host recorded in each campaign JSON (`rand-m5`, except the first
campaign's `Mac` label). Each JSON records its measured `git_sha` and UTC
date, from 2026-10-28 through 2026-12-04. These files preserve the original
render and memory comparison behind the phase B decision; the paired HTML
files are the pages produced for those campaigns.

## What was measured

Template render time (`ms_per_run`) and RSS (`subprocess_rss_bytes`,
`in_process_rss_bytes`) for 5 routes. Each route is a `cases[]` entry in a
`*.campaign.json` file:

| `id` | `label` | Route |
|---|---|---|
| `cli` | `sc_compose_cli_only` | sc-compose CLI only |
| `py_render` | `python_render_only` | Python render only |
| `py_hook` | `cpython_hook (PythonHook::invoke)` | CPython hook (`PythonHook::invoke`) |
| `monty` | `monty_host_bridge + sc-compose CLI` | Monty host bridge + CLI |
| `production_bridge` | `production monty_host bridge` | Production bridge through a cron tick |

Each case's `strategy` field describes its route in full.

## Limits

- Only one mean per case per campaign (`ms_per_run`, over `timed_iters`
  iterations) was retained. There are no per-iteration samples, so medians
  and percentiles are not available.
- 17 campaigns were run between 28 Oct and 4 Dec 2026 on rand-m5. The first
  campaign (`20261028T230213Z-Mac`) records the host label `Mac`.
- Each `*.html` file is the original page for its campaign. `index.html` is
  the original index.
