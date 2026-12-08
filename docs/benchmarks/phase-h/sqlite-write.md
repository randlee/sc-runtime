# SQLite benchmark summaries

These are recorded values for the named sources, not a fresh measurement of later code.
The producer computes statistics once; the release gate checks compact-summary consistency,
provenance and source freshness. It cannot recompute raw samples absent from Git.

| Campaign | Write median / reference (rows/s) | Transaction median / reference (rows/s) | Samples | Errors |
|---|---:|---:|---:|---:|
| [2026-12-08 report](../../../site/reports/benchmark-sqlite/20261208T073701Z-rand-m5.summary.html) | 159,949.11 / 44,936.59 | 25,594.74 / 20,570.41 | 40 | 0 |
| [2026-12-07 report](../../../site/reports/benchmark-sqlite/20261207T163841Z-rand-m5.summary.html) | 159,790.46 / 44,586.17 | 25,909.63 / 21,564.86 | 40 | 0 |

The compact JSON summaries beside each report retain full-precision values and the recorded
full source commit, benchmark tag, host, toolchain, start/end times, qualified reference
and contention disposition. Unrecorded historical source branches remain unavailable.
Both campaigns meet the current write median floor of 140,000 rows/s and transaction
median floor of 24,000 rows/s, and exceed their corresponding reference medians.
Row accounting is equal for all recorded samples.

The December 7 source is `48f8ed02a4fc0c22bad8226768f141f639094c3b`
(tag `benchmark-v0.5.0`); its original write floor was 46,000 rows/s.
The December 8 source is `69320c25bc91a3e090450ec67cb6ab4b32ed42f5`
(tag `benchmark-v0.5.0-rc.2`). The qualified reference is atm-core
`08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.

[All suites](../../../site/reports/benchmarks/index.html) include the companion hook
latencies (report-only) and historical Monty compose reports. Statistical raw samples,
CPU/process dumps, build logs and metadata dumps are not tracked.
