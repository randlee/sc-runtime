# Dispatch benchmark (sc-cron)

Operator doc for the **`cron`** benchmark subsystem
([ADR-RUN-0015](../architecture.md)). It measures the time of one
`Scheduler::run_due` call. The Monty and Python hook paths are measured by the
`monty` subsystem ([benchmark-monty.md](benchmark-monty.md)), cases
`production_bridge` (`run_due` → `run_monty_due` → `drive_feed` →
`MontyHostRegistry::invoke`) and `py_hook` (`PythonHook::invoke`); this
subsystem does not repeat them.

## How to run

On the controlled host `atmbench@rand-m5`, in a clean checkout, from the repo
root (preflight: [`.claude/skills/benchmark-run/SKILL.md`](../../.claude/skills/benchmark-run/SKILL.md)):

```bash
SC_CRON_BENCH=1 rustup run 1.98.1 cargo test -p sc-cron --release \
  --test dispatch_bench -- --ignored --nocapture bench_dispatch_run_due
```

The harness prints one line per case and writes
`target/sc-cron-dispatch-bench/dispatch.report.json` (or
`$CARGO_TARGET_DIR/sc-cron-dispatch-bench/dispatch.report.json`). Without
`SC_CRON_BENCH=1` the ignored test returns at once and measures nothing.

A run on any other machine or account only checks that the harness works; its
numbers are not a baseline.

There is no `scripts/benchmark/cron/campaign.py` yet, so
`just --justfile scripts/benchmark/justfile benchmark cron` does not exist and
nothing is published under `site/reports/benchmark-cron/`.
`scripts/benchmark/check_release_evidence.py` rejects every subsystem other
than `monty`, and its tests run in `just test`; the campaign is added
together with a `cron` contract in that script.

## Case ids

| Case id | Due rows per `run_due` |
|---------|------------------------|
| `dispatch_due_1` | 1 |
| `dispatch_due_100` | 100 |
| `dispatch_due_1000` | 1000 |

Each case times 101 `run_due` calls after 5 untimed ones and reports the
median. The compared number is `median_ms_per_run`.

## Controlled inputs

- Clock: `ManualClock`, advanced 60 seconds before each `run_due`, so every
  row is due on every call.
- Jitter: `SeqJitter::default()`, which returns zero.
- Rows: Rust-hook schedules on `0 * * * * *`, all enabled, a fixed count.
- Job: the stop check continues and the run returns `RunOutcome::Ok` at once.
- Store: an in-memory double with no I/O. Every run-state call takes one
  lock and writes one row by index; `list_active` clones the active rows.
- Runtime: tokio current-thread; store calls go to the blocking pool, as in
  production.

The harness sleeps nowhere, arms no real timer and asserts on no duration.

## Store calls per `run_due`

`run_due_store_call_counts` in `crates/sc-cron/tests/dispatch_bench.rs` runs
in default CI and fails when a count changes. For N due recurring Rust rows:

| Store call | Calls | Made by |
|------------|-------|---------|
| `list_active` | 1 | `drive` |
| `set_next` | 2N | `store_next_before_launch`, then with the record in `record_due` |
| `record_run` | N | `record_due` |
| `stop` | 0 | |
| `disable` | 0 | |
| `get` | 0 | |

With no row due: one `list_active` and nothing else.

## Baseline

The baseline revision is `c4d15d0` (`origin/integrate/phase-g`). The harness
uses only items that exist at that revision, so it can be copied into a
checkout of it.

No baseline has been measured on `atmbench@rand-m5`, and no
`baselines.json` exists for this subsystem. The compared number is the
`median_ms_per_run` of each case from a release build on that host at that
revision. The regression ceiling comes from the NFR for dispatch time, not
from this benchmark.

## Layout

| Path | Role |
|------|------|
| `crates/sc-cron/tests/dispatch_bench.rs` | store-call count test (CI) and the ignored timing harness |
| `target/sc-cron-dispatch-bench/dispatch.report.json` | harness output |
