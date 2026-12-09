# Phase H SQLite write benchmark

Source: `48f8ed02a4fc0c22bad8226768f141f639094c3b`. Reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.

Write median: 159790.46 rows/s; reference: 44586.17 rows/s. Transaction median: 25909.63 rows/s; reference: 21564.86 rows/s.

Zero errors and admitted = completed = persisted for all samples. The raw
campaign and samples remain in Git history at `95e7857`; the
[current report JSON](../../../site/reports/benchmark/data/sqlite/20261207T163841Z-rand-m5-report-4.json)
retains their measured values.

Measured tag: `benchmark-v0.5.0`. All 40 predeclared samples were retained, with no exclusions or reruns. Every sample has zero errors and admitted = completed = persisted rows; raw sample stderr is empty. Both cases exceed the reference median, and write exceeds the 46,000 rows/s floor. These measurements describe the named source, not full release acceptance.

The probes were freshly built with locked dependencies using Rust 1.98.1 and macOS SDK 26.5. SQLite and storage features resolve to `async` only, without `test-util`. The controller used Python 3.14.7; the Python hook used `/usr/bin/python3` 3.9.6 and the bash hook used Apple's jq 1.7.1. One pre-sample setup attempt selected Homebrew Cargo, which rejected Rustup's `+1.98.1`; its failure log is retained. The successful attempt selected Rustup shims before Homebrew in the process-local PATH, with an explicit Xcode SDK. No persistent host configuration changed.

The team held builds and tests during the measured window. Jev work observed during setup had exited before the first sample; the final start snapshot showed no replacement Jev process or Cargo/Rust compiler/test gate. Ordinary herdr/cmux background activity remained. This was not a zero-load host, and the snapshots are not continuous monitoring. See [preflight, build hashes and tool versions](campaign-support/20261207T163253Z-rand-m5/preflight.json), [measurement start/end and exact commands](campaign-support/20261207T163253Z-rand-m5/measurement-state.json), and [retained setup logs and process snapshots](campaign-support/20261207T163253Z-rand-m5/).

The companion [hook report](../../../site/reports/benchmark/hook-benchmark-v0.5.0.html) records aggregate values from 50 cold and 50 warm invocations for each of Monty, Python and bash through sc-cron, with logging Off. Every invocation returned the expected output. The release gate checks the recorded medians against the six hook ceilings.
