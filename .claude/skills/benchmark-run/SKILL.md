---
name: benchmark-run
description: Run, review, and retain sc-runtime hook and SQLite benchmark campaigns.
---

# Benchmark run

Authoritative measurements run on `atmbench@rand-m5` from the clean, pushed
source revision tagged `benchmark-v<workspace-version>` or the selected
`benchmark-v<workspace-version>-rc.N`, using Rust 1.98.1.
Coordinate a quiet window: builds, tests and other workloads on the host can
change the results. A local or debug probe is a functional check, not benchmark
evidence. Record the exact source, toolchain, host and any observed contention.

The SQLite campaign uses the existing paired phase-g workload: ten alternating
processes per side and case, 512 callers, 1,000 rows per interval, two rows per
transaction, at least ten intervals and twenty seconds per process. It compares
the runtime to the qualified atm-core `08db61f4` binary. Each sample must have
zero errors and admitted = completed = persisted rows; write median must be at
least 140,000 rows/s and transaction median at least 24,000 rows/s. Both medians
must be at least the corresponding reference median. The hook campaign runs
the same JSON transformation through sc-cron as Monty, Python and bash, with
logging Off; it reports cold and warm median and p99 without a latency floor.
Every invocation must return the expected output.

On the controlled host, verify the source tag and prerequisites, then run:

```sh
rustup run 1.98.1 rustc --version
hostname -s
# For the 0.5.0 release, select the new immutable tag for both campaigns
# and leave it set for SQLite publication below. The older tag is unchanged.
export SC_BENCHMARK_TAG=benchmark-v0.5.0-rc.2
just --justfile scripts/benchmark/justfile benchmark hooks
just --justfile scripts/benchmark/justfile benchmark sqlite
```

The hook probe needs `/bin/bash`, `/usr/bin/jq` and `/usr/bin/python3` (or an
absolute `SC_BENCH_PYTHON` for the Python hook). SQLite's runner checks the
qualified reference binary and clean source checkout; `SC_SQLITE_REFERENCE` and
`SC_SQLITE_REFERENCE_SOURCE` may point to those existing artifacts. If a probe,
toolchain, reference or release binary is unavailable, prepare it as described
in [the historical SQLite procedure](../../../docs/benchmarks/phase-g/sqlite-copy.md)
and rerun; never substitute a different workload or host.

The public [benchmark overview](../../../site/reports/benchmark/index.html) includes exactly two benchmarks: hooks and SQLite. Original hook audit results remain in `site/reports/benchmark-hook/`.
SQLite raw campaign JSON, sample JSONL and stderr are retained in
`docs/benchmarks/phase-h/sqlite-write-results/`; its JSON/HTML report is in
`site/reports/benchmark-sqlite/`. Inspect the source, all samples, failure and
accounting fields before staging:

```sh
just --justfile scripts/benchmark/justfile benchmark-show hooks
just --justfile scripts/benchmark/justfile benchmark-show sqlite
just --justfile scripts/benchmark/justfile benchmark-publish hooks
just --justfile scripts/benchmark/justfile benchmark-publish sqlite
```

The publish commands stage evidence; they do not commit or push it. Commit the
raw data and reports together after review. Preserve failed or incomplete raw
runs as evidence; never overwrite an older campaign. Phase-B render data remain in Git for historical audit and are excluded from the public benchmark pages.

Release preflight uses `python3 scripts/check_benchmark_tag.py --tag benchmark-v0.5.0-rc.2`.
The gate selects its tag from `--tag` (or the version-based default), ignoring
`SC_BENCHMARK_TAG`; the environment selection is for campaign recording and
SQLite publication. Both campaigns and the
SQLite raw samples must be committed after the remote benchmark tag, name its
commit, and retain matching source blobs. The new data JSONs under `site/reports/benchmark/data/hook/` and `site/reports/benchmark/data/sqlite/` are converted with `python3 scripts/reports/benchmark/convert.py` and independently reviewed, then rendered with `python3 scripts/reports/benchmark/render.py`. The gate re-verifies statistics against the original Git blobs; HTML is never compared. Original audit files stay unchanged for 0.5.0. The tag must be an ancestor of HEAD.
Changes to `*.rs`, Cargo manifests and locks, rust-toolchain files or
`scripts/benchmark` after the tag require new measurements; changes outside
those material paths do not. Run the selected-tag campaigns directly on the
controlled host: `run_remote_gate.py` does not forward `SC_BENCHMARK_TAG`.
For the default tag, a workstation can run the controlled-host gate with
`python3 scripts/benchmark/run_remote_gate.py`; preserve its returned raw
and report files and commit them before preflight. Independent review remains
necessary: these checks validate recorded data, not the honesty of its author.
