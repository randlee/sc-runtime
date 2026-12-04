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
root (procedure: [`.claude/skills/benchmark-run/SKILL.md`](../../.claude/skills/benchmark-run/SKILL.md)):

```bash
just --justfile scripts/benchmark/justfile benchmark cron
just --justfile scripts/benchmark/justfile benchmark-show cron
just --justfile scripts/benchmark/justfile benchmark-publish cron
```

`benchmark cron` runs the release harness with `SC_CRON_BENCH=1` on Rust
1.98.1 and writes an immutable campaign under `site/reports/benchmark-cron/`.
The campaign records the user, the host label, the git SHA and whether the
checkout is the baseline revision's product source.

A run anywhere else is for checking that the harness works. Give it its own
host label and keep it out of `site/reports/`:

```bash
SC_BENCH_HOST_LABEL=<label> python3 scripts/benchmark/cron/campaign.py --report-dir <dir>
```

`python3 scripts/benchmark/cron/campaign.py --self-check` exercises the
packager on fixed numbers and runs no benchmark.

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

The baseline revision is `c4d15d0` (`origin/integrate/phase-g`), recorded as
`sha` in `scripts/benchmark/cron/baselines.json`. The harness uses only items
that exist at that revision.

The baseline medians are `null` until a campaign has been measured on
`atmbench@rand-m5` on that revision's product source. Record them with:

```bash
python3 scripts/benchmark/cron/campaign.py --record-baseline <campaign-id>
```

The command refuses a campaign from another user or host, a checkout that
differs from `c4d15d0` outside the harness paths, a dirty checkout, a debug
build and a baseline that is already recorded. Commit `baselines.json` with
the campaign it names.

`max_ms_per_run` is the regression ceiling per case. It is `null`, so a
campaign's status is `MEASURED`, not `PASS`. The ceiling comes from the NFR
for dispatch time, not from this benchmark.

## Layout

| Path | Role |
|------|------|
| `crates/sc-cron/tests/dispatch_bench.rs` | store-call count test (CI) and the ignored timing harness |
| `scripts/benchmark/cron/campaign.py` | runs the harness, packages campaigns, records the baseline |
| `scripts/benchmark/cron/baselines.json` | baseline revision, baseline medians, ceilings |
| `site/reports/benchmark-cron/` | immutable `*.campaign.json`, HTML, `index.html` |
| `target/sc-cron-dispatch-bench/dispatch.report.json` | harness output that `campaign.py` packages |

`scripts/benchmark/check_gate.py` finds this subsystem through its
`campaign.py` and runs `campaign.py --gate`.
`scripts/benchmark/check_release_evidence.py` accepts only the `monty`
subsystem and rejects any other one, so release preflight fails for `cron`
until that script has a contract for it.
