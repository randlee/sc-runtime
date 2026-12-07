# Final SQLite copy: paired D5 write-rate campaign

Status: **PASS** — 40/40 predeclared samples collected. Independent review is required for closure.

Measured source: `4b2a54b94791571ddfc7685a7ee72fb64593544c`. Reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`. Controlled account/host: `atmbench@rand-m5`. Measurement began `2026-12-06T00:11:58.555980+00:00`. Rust 1.98.1, release profile, SDK 26.5 on both binaries.

The denominator is ten fresh processes per side per case, alternating A/B then B/A. Both sides use the unchanged shared workload: 512 callers, 1,000 rows per interval, two rows per transaction, at least ten intervals and twenty seconds per process. A process rate is the median of its interval row-write rates; a campaign rate is the median of its ten process rates. The countermetrics are zero errors and admitted = completed = persisted rows in every process. Rows/elapsed seconds is retained as a separate diagnostic.

| Case | sc-runtime median row writes/s | atm-core median row writes/s | Gate |
| --- | ---: | ---: | --- |
| write | 122,534.34 | 42,805.77 | PASS (2.863× reference) |
| transaction | 25,108.12 | 20,593.04 | PASS (1.219× reference) |

Write requires at least 46,000 row writes/s and at least the reference median. Transaction requires at least the reference median. Both cases require zero errors and matching persistence counters; transaction row rates divide by two for transactions/s.

Observed errors: **0**. Persistence equality holds for **40/40** samples. Stderr: **0 bytes**. No measured sample was discarded or rerun.

| Case | Repetition | Side | Median row writes/s | Rows | Errors | Seconds | Rows/seconds |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| write | 0 | sc-runtime | 120,931.18 | 2,299,000 | 0 | 20.003977 | 114,927.14 |
| write | 0 | atm-core | 42,577.65 | 815,000 | 0 | 20.013273 | 40,722.97 |
| write | 1 | atm-core | 43,033.89 | 823,000 | 0 | 20.016010 | 41,117.09 |
| write | 1 | sc-runtime | 120,449.88 | 2,112,000 | 0 | 20.013778 | 105,527.30 |
| write | 2 | sc-runtime | 107,784.75 | 1,795,000 | 0 | 20.003056 | 89,736.29 |
| write | 2 | atm-core | 22,342.41 | 420,000 | 0 | 20.033618 | 20,964.76 |
| write | 3 | atm-core | 24,412.00 | 421,000 | 0 | 20.001588 | 21,048.33 |
| write | 3 | sc-runtime | 109,924.64 | 1,830,000 | 0 | 20.001240 | 91,494.33 |
| write | 4 | sc-runtime | 104,453.64 | 1,791,000 | 0 | 20.001144 | 89,544.88 |
| write | 4 | atm-core | 36,913.49 | 612,000 | 0 | 20.015805 | 30,575.84 |
| write | 5 | atm-core | 44,485.77 | 844,000 | 0 | 20.000421 | 42,199.11 |
| write | 5 | sc-runtime | 125,975.00 | 2,419,000 | 0 | 20.004746 | 120,921.31 |
| write | 6 | sc-runtime | 124,775.15 | 2,390,000 | 0 | 20.004609 | 119,472.47 |
| write | 6 | atm-core | 44,637.63 | 845,000 | 0 | 20.018631 | 42,210.68 |
| write | 7 | atm-core | 42,575.31 | 823,000 | 0 | 20.007171 | 41,135.25 |
| write | 7 | sc-runtime | 125,813.86 | 2,405,000 | 0 | 20.010113 | 120,189.23 |
| write | 8 | sc-runtime | 125,991.20 | 2,416,000 | 0 | 20.003457 | 120,779.13 |
| write | 8 | atm-core | 44,723.09 | 848,000 | 0 | 20.001157 | 42,397.55 |
| write | 9 | atm-core | 43,354.03 | 834,000 | 0 | 20.003782 | 41,692.12 |
| write | 9 | sc-runtime | 124,137.49 | 2,393,000 | 0 | 20.001852 | 119,638.92 |
| transaction | 0 | sc-runtime | 25,755.27 | 506,000 | 0 | 20.011235 | 25,285.80 |
| transaction | 0 | atm-core | 20,984.89 | 417,000 | 0 | 20.041934 | 20,806.38 |
| transaction | 1 | atm-core | 20,507.55 | 382,000 | 0 | 20.014559 | 19,086.11 |
| transaction | 1 | sc-runtime | 25,335.27 | 500,000 | 0 | 20.037317 | 24,953.44 |
| transaction | 2 | sc-runtime | 24,818.03 | 345,000 | 0 | 20.407827 | 16,905.28 |
| transaction | 2 | atm-core | 19,063.96 | 377,000 | 0 | 20.033280 | 18,818.69 |
| transaction | 3 | atm-core | 18,540.39 | 367,000 | 0 | 20.028655 | 18,323.75 |
| transaction | 3 | sc-runtime | 25,146.95 | 341,000 | 0 | 20.025467 | 17,028.32 |
| transaction | 4 | sc-runtime | 24,930.40 | 173,000 | 0 | 20.052634 | 8,627.30 |
| transaction | 4 | atm-core | 20,184.32 | 394,000 | 0 | 20.005458 | 19,694.63 |
| transaction | 5 | atm-core | 21,143.20 | 422,000 | 0 | 20.008680 | 21,090.85 |
| transaction | 5 | sc-runtime | 25,273.00 | 328,000 | 0 | 20.654174 | 15,880.57 |
| transaction | 6 | sc-runtime | 25,069.29 | 228,000 | 0 | 20.280862 | 11,242.13 |
| transaction | 6 | atm-core | 20,887.70 | 412,000 | 0 | 20.032317 | 20,566.77 |
| transaction | 7 | atm-core | 20,678.53 | 407,000 | 0 | 20.031865 | 20,317.63 |
| transaction | 7 | sc-runtime | 25,218.39 | 448,000 | 0 | 20.038538 | 22,356.92 |
| transaction | 8 | sc-runtime | 24,458.70 | 413,000 | 0 | 20.000699 | 20,649.28 |
| transaction | 8 | atm-core | 20,365.13 | 351,000 | 0 | 20.016942 | 17,535.15 |
| transaction | 9 | atm-core | 20,956.82 | 416,000 | 0 | 20.007771 | 20,791.92 |
| transaction | 9 | sc-runtime | 25,048.14 | 436,000 | 0 | 20.026305 | 21,771.37 |

## Source and feature controls

The copy gate classifies all 220 declarations across nine named upstream files exactly once: 78 token-exact copies, 118 explicitly approved omissions, three isolated defect fixes, and 21 members/replaced atomic helpers of the qualified reader group. Pyr independently verified source `4b2a54b94791571ddfc7685a7ee72fb64593544c` and a failing omission mutation. Declared defect fixes remain explicitly “needs Rand/upstream”; a successful copy or performance gate does not ratify them. At the measured revision, SQLite production is 3,914 lines and storage is 685, with unchanged exclusions. The earlier 3,902 count preceded the final rebase that also brought in `.196` (confirmed rollback outcomes). The SQLite and storage source trees match between measured `4b2a54b` and evidence head `0cba5d8`. Changes from `.157` and `.158` affect other crates, outside this adapter measurement.

The external runtime harness depends on SQLite and storage with `default-features = false, features = ["async"]`; captured Cargo metadata confirms exactly `async`, with no `test-util`. Production deadlines are unchanged. The harness avoids the crate example’s dev self-edge. The reference is the same immutable normal-feature binary from the earlier controlled campaign, SHA-256 `6c98846450ce09dbe0c00d3d572fc7e8870216d5684cd822861e2407e7c716c9`, from pinned atm-core 08db61f4.

The shared workload SHA-256 is `2a6f44bc14d65a928ab286c6187c63a7d5199271f7fd477b1e59a15769eb95b1`. The runtime probe’s only source adaptation moves its metadata citation to the actual `src/copied/shared_db.rs`; timing and workload logic are unchanged. Native connection-setting citations and observed WAL modes remain in every raw sample. Synchronous mode is not directly observed on the writer connection.

The copied prior lock needed only the workspace package versions changed from 0.4.0 to 0.5.0; the before/after lock diff is retained. A host CLT SDK mismatch failed setup before measurement; selecting Xcode’s SDK 26.5 fixed the build. Both failed setup logs are retained, and the final build used `--locked`. These were setup failures, with no measured samples started.

## Shared-host context and interpretation

Load at measurement start: `16:11  up 20:30, 3 users, load averages: 4.29 6.43 9.05`. A lead-directed, two-job rustdoc task at nice priority overlapped from `2026-12-06T00:14:16.995998Z` to `2026-12-06T00:15:21Z`; the overlap is retained in preflight metadata and all affected samples remain in the denominator.

The reference retains ATM envelope/projection/FTS work and a transaction `spawn_blocking` hop. This is the predeclared adapter comparison. It does not isolate writer-loop or allocation cost. Read-fanout and mixed-read cases were outside this campaign.

## Evidence and reproduction

### 2026-12-07 write-only recheck

On `atmbench@rand-m5`, the existing paired runner measured integration commit
`77170613a711064dbc2b0ba492280e43f22e364d` against the same atm-core reference
(`08db61f4f4e5057b1f6b77301a9a6766b2224a1d`). Ten 20-second runs per side
produced a median of **125,261 writes/s** for sc-runtime and **45,061 writes/s**
for atm-core. The 99th percentile of the individual batch-throughput samples
(nearest rank, 24,284 sc-runtime batches and 8,594 atm-core batches) was
**135,640** and **51,662 writes/s**, respectively. Sc-runtime exceeded the
46,000 writes/s floor. Both sides had zero errors and all admitted rows were
persisted. The five-second process monitor observed no build overlap.

The earlier 122,534 writes/s median measured `4b2a54b`, with two-job rustdoc
overlap recorded above. The new result is about 2.2% higher; this comparison
does not establish that the earlier measurement was incorrect. This write-only
diagnostic is not the full post-prerelease release-preflight campaign.
[Campaign JSON](sqlite-copy-results/20261207T024253Z-rand-m5/campaign.json),
[raw samples](sqlite-copy-results/20261207T024253Z-rand-m5/samples.jsonl),
[preflight](sqlite-copy-results/20261207T024253Z-rand-m5/preflight.txt),
and [overlap log](sqlite-copy-results/20261207T024253Z-rand-m5/build-overlap.log).

[Campaign JSON](sqlite-copy-results/20261206T001158Z-rand-m5/campaign.json), [raw samples](sqlite-copy-results/20261206T001158Z-rand-m5/samples.jsonl), [preflight and hashes](sqlite-copy-results/20261206T001158Z-rand-m5/preflight.json), [normal-feature Cargo metadata](sqlite-copy-results/20261206T001158Z-rand-m5/runtime-metadata.json), [stderr](sqlite-copy-results/20261206T001158Z-rand-m5/stderr.log). Exact manifests, locks, probe/workload sources, runner, lock refresh and build logs are retained beside those files.

```sh
export DEVELOPER_DIR=/Applications/Xcode-26.6.0.app/Contents/Developer
export SDKROOT="$DEVELOPER_DIR/Platforms/MacOSX.platform/Developer/SDKs/MacOSX26.5.sdk"
CARGO_BUILD_JOBS=4 cargo +1.98.1 build --release --locked --manifest-path <runtime-harness>/Cargo.toml
python3 <measured-campaign.py.txt> --runtime <runtime-probe> --reference <reference-probe> --runtime-source <clean-source-at-4b2a54b> --reference-source <clean-atm-core-at-08db61f4> --output <campaign.json> > <samples.jsonl> 2> <stderr.log>
```

For a new release, use the same archived runner through `just benchmark sqlite`.
Build the probes as above, select a unique directory under
`site/reports/benchmark-sqlite/`, and run after creating a prerelease tag:

```sh
run_id="$(date -u +%Y%m%dT%H%M%SZ)-rand-m5"
mkdir -p site/reports/benchmark-sqlite
mkdir "site/reports/benchmark-sqlite/$run_id"
just benchmark sqlite --runtime <runtime-probe> --reference <reference-probe> --runtime-source <source-checkout> --reference-source <atm-core-checkout> --output "site/reports/benchmark-sqlite/$run_id/campaign.json" > "site/reports/benchmark-sqlite/$run_id/samples.jsonl" 2> "site/reports/benchmark-sqlite/$run_id/stderr.log"
```

Review, commit and push the campaign JSON, raw samples and stderr for every
run, including failures. Release preflight requires both SQLite and Monty
evidence committed after an ancestral prerelease, with no intervening material
source, dependency or benchmark changes. Publishing-only changes can follow.
