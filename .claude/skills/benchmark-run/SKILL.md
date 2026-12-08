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
just --justfile scripts/benchmark/justfile benchmark hook
just --justfile scripts/benchmark/justfile benchmark sqlite
```

The hook probe needs `/bin/bash`, `/usr/bin/jq` and `/usr/bin/python3` (or an
absolute `SC_BENCH_PYTHON` for the Python hook). SQLite's runner checks the
qualified reference binary and clean source checkout; `SC_SQLITE_REFERENCE` and
`SC_SQLITE_REFERENCE_SOURCE` may point to those existing artifacts. If a probe,
toolchain, reference or release binary is unavailable, prepare it as described
in [the historical SQLite procedure](../../../docs/benchmarks/phase-g/sqlite-copy.md)
and rerun; never substitute a different workload or host.

Hook results are retained as compact summary JSON and HTML in `site/reports/benchmark-hook/`.
SQLite retains compact summary JSON and HTML in
`site/reports/benchmark-sqlite/`. Raw timing arrays, samples, database files,
process/CPU dumps, build logs and metadata dumps are never committed. SQLite
raw data may remain outside the checkout under the operator's host-local
`~/.local/state/sc-runtime/benchmark-sqlite/` directory. Summary values are
computed once by the producer. SQLite percentiles and min/max are computed
over the ten per-process median rates for each case and side. The gate checks their consistency and provenance;
it cannot re-verify raw measurements that are absent from Git.
Use `SC_BENCH_CONTENTION` to record observed host contention in the summary.
Unknown branch/timestamp provenance must remain explicitly unavailable.

Inspect the source, all samples, failure and
accounting fields before staging:

```sh
just --justfile scripts/benchmark/justfile benchmark-show hook
just --justfile scripts/benchmark/justfile benchmark-show sqlite
just --justfile scripts/benchmark/justfile benchmark-publish hook
just --justfile scripts/benchmark/justfile benchmark-publish sqlite
```

The publish commands stage evidence; they do not commit or push it. Commit only compact summary values and rendered reports after review. Retain
failed/incomplete status and any available summary values. Raw data may remain
host-local, outside Git; never overwrite an older summary. Historical Monty values are preserved in compact summaries.

Release preflight uses `python3 scripts/check_benchmark_tag.py --tag benchmark-v0.5.0-rc.2`.
The gate selects its tag from `--tag` (or the version-based default), ignoring
`SC_BENCHMARK_TAG`; the environment selection is for campaign recording and
SQLite publication. Both compact campaign summaries must be committed after the remote benchmark tag, name its
commit, and retain matching report twins. The tag must be an ancestor of HEAD.
Changes to `*.rs`, Cargo manifests and locks, rust-toolchain files or
`scripts/benchmark` after the tag require new measurements; changes outside
those material paths do not. Run the selected-tag campaigns directly on the
controlled host: `run_remote_gate.py` does not forward `SC_BENCHMARK_TAG`.
For the default tag, a workstation can run the controlled-host gate with
`python3 scripts/benchmark/run_remote_gate.py`; preserve only its returned summary JSON and HTML files and commit them before preflight. Independent review remains
necessary: these checks validate recorded data, not the honesty of its author.


The public overview is rendered with `python3 scripts/benchmark/render_site.py`.
It uses the actual sc-compose XHTML panel/report pattern copied from
`sc-compose@c4dd08c1ac35514102ed80c519819aac051e6e08`,
`.claude/skills/html-report/templates/fuzz-run-agent.xhtml.j2` and
`fuzz-run-report.html.j2`; the installed `sc-compose render` renders both.
The one-time `convert_summaries.py` conversion computes historical values through
the same producer functions. It never runs a benchmark or moves a tag.
