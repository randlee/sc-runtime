---
name: benchmark-run
description: Run, review, and retain sc-runtime hook and SQLite benchmark campaigns.
---

# Benchmark run

Run benchmarks only when all release content has landed. Measure after the
version bump, at the exact final release version. Use the controlled
host `atmbench@rand-m5`, a clean pushed source tagged with the benchmark tag set in `release/publish-preflight.toml`,
and a quiet window. Never substitute a workload or host. Changes after the tag
to `*.rs`, Cargo manifests or locks, rust-toolchain files, or `scripts/benchmark`
require new measurements.

At the repository root, `just benchmark` lists the commands. Run
`just benchmark hooks` and `just benchmark sqlite`.

SQLite uses 11 runs per case (historical campaigns used 10). Pass requires
median rates of at least 140,000 write and 24,000 transaction row writes per
second, with zero errors. Hook measures 50 cold and 50 warm calls per kind,
including Python 3.11 and 3.15; the runner records interpreter versions. Its
median ceilings are 0.5/0.25 ms for Monty, 60/60 ms for each Python version,
and 8/8 ms for bash (cold/warm). The p99 values are reported but do not
affect pass/fail.

Each runner writes one JSON file in the sc-compose report format and renders
HTML under `site/reports/benchmark/`. Commit both. Any error fails the run;
the gate requires zero errors. Determine whether the cause is code or the
environment, resolve it, and run the benchmark again.

After publication, a panel JSON may change only in `run.note` or `run.notes`;
regenerate and commit its XHTML and release HTML byte-identically with the renderer. Any other panel change needs a new campaign.

After the release-ready measurements, commit the results, run
release preflight (`python3 scripts/check_benchmark_tag.py`) against the
new tag, then publish through the publisher teammate.
