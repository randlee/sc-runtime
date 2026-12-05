# Phase-g paired SQLite write-rate campaign

Status: PASS — measured campaign on the run-2 wave-4 storage path. Independent review is required for closure.

Measured source: `296c2bf3fa6c871b62532d4e9f712dd4f2340f36` (the examples-only copy over `bc72f90`). Reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`. Host/account: `rand-m5` / `atmbench`. Rust: `rustc 1.98.1 (48a229cea 2026-09-01)`. Cargo profile: release, Rust 1.98.1, four build jobs. Both source checkouts were clean; harnesses and binaries were outside them.

The predeclared denominator is ten processes per side per case, alternating A/B then B/A on each repetition. Every process uses the identical shared workload: 512 callers, 1,000 rows per interval, two rows per transaction, at least ten intervals and at least twenty seconds. Each process rate is the median of its interval row-write rates; the campaign rate is the median of those ten process rates. The countermetrics are zero errors and equality of admitted, successful and persisted row counts in every process. Total rows divided by measured seconds is also shown as a diagnostic, not an acceptance criterion.

| Case | sc-runtime median row writes/s | atm-core median row writes/s | Comparison |
| --- | ---: | ---: | --- |
| write | 123,778.15 | 41,268.19 | PASS (2.999× reference) |
| transaction | 23,322.35 | 18,868.18 | PASS (1.236× reference) |

The 46,000 writes/s floor applies to the write case; the paired transaction case also requires at least the reference median. Both cases require zero errors. Transaction row rates divide by two to obtain transactions/s.

| Case | Repetition | Side | Median row writes/s | Rows | Errors | Seconds | Rows/seconds |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| write | 0 | sc-runtime | 118,361.00 | 1,982,000 | 0 | 20.001744 | 99,091.36 |
| write | 0 | atm-core | 21,223.72 | 407,000 | 0 | 20.007600 | 20,342.27 |
| write | 1 | atm-core | 35,343.86 | 565,000 | 0 | 20.021802 | 28,219.24 |
| write | 1 | sc-runtime | 121,530.07 | 2,079,000 | 0 | 20.004779 | 103,925.17 |
| write | 2 | sc-runtime | 124,433.89 | 2,130,000 | 0 | 20.004840 | 106,474.23 |
| write | 2 | atm-core | 30,792.29 | 537,000 | 0 | 20.015503 | 26,829.20 |
| write | 3 | atm-core | 32,396.49 | 579,000 | 0 | 20.008650 | 28,937.49 |
| write | 3 | sc-runtime | 123,507.62 | 2,240,000 | 0 | 20.005758 | 111,967.77 |
| write | 4 | sc-runtime | 123,588.07 | 2,362,000 | 0 | 20.009563 | 118,043.56 |
| write | 4 | atm-core | 40,900.28 | 785,000 | 0 | 20.014317 | 39,221.92 |
| write | 5 | atm-core | 42,378.72 | 813,000 | 0 | 20.015359 | 40,618.81 |
| write | 5 | sc-runtime | 125,722.91 | 2,413,000 | 0 | 20.006209 | 120,612.55 |
| write | 6 | sc-runtime | 126,675.83 | 2,423,000 | 0 | 20.007233 | 121,106.20 |
| write | 6 | atm-core | 42,739.65 | 816,000 | 0 | 20.022852 | 40,753.44 |
| write | 7 | atm-core | 42,283.15 | 810,000 | 0 | 20.020455 | 40,458.62 |
| write | 7 | sc-runtime | 123,968.23 | 2,329,000 | 0 | 20.004109 | 116,426.08 |
| write | 8 | sc-runtime | 122,713.81 | 2,333,000 | 0 | 20.008433 | 116,600.84 |
| write | 8 | atm-core | 42,588.95 | 816,000 | 0 | 20.012653 | 40,774.20 |
| write | 9 | atm-core | 41,636.09 | 803,000 | 0 | 20.033032 | 40,083.80 |
| write | 9 | sc-runtime | 126,193.24 | 2,410,000 | 0 | 20.004876 | 120,470.63 |
| transaction | 0 | sc-runtime | 22,769.84 | 241,000 | 0 | 21.334401 | 11,296.31 |
| transaction | 0 | atm-core | 17,243.66 | 289,000 | 0 | 20.049719 | 14,414.17 |
| transaction | 1 | atm-core | 19,155.41 | 361,000 | 0 | 20.018199 | 18,033.59 |
| transaction | 1 | sc-runtime | 24,822.84 | 472,000 | 0 | 20.003217 | 23,596.20 |
| transaction | 2 | sc-runtime | 24,432.33 | 348,000 | 0 | 23.029738 | 15,110.90 |
| transaction | 2 | atm-core | 19,913.95 | 380,000 | 0 | 20.042262 | 18,959.94 |
| transaction | 3 | atm-core | 19,677.41 | 385,000 | 0 | 20.040236 | 19,211.35 |
| transaction | 3 | sc-runtime | 24,576.62 | 236,000 | 0 | 20.173046 | 11,698.78 |
| transaction | 4 | sc-runtime | 21,688.22 | 130,000 | 0 | 21.560257 | 6,029.61 |
| transaction | 4 | atm-core | 19,770.58 | 385,000 | 0 | 20.042144 | 19,209.52 |
| transaction | 5 | atm-core | 19,950.70 | 386,000 | 0 | 20.037241 | 19,264.13 |
| transaction | 5 | sc-runtime | 24,162.13 | 295,000 | 0 | 24.129424 | 12,225.74 |
| transaction | 6 | sc-runtime | 23,874.87 | 199,000 | 0 | 22.658469 | 8,782.59 |
| transaction | 6 | atm-core | 15,493.78 | 295,000 | 0 | 20.018206 | 14,736.59 |
| transaction | 7 | atm-core | 16,527.87 | 312,000 | 0 | 20.038616 | 15,569.94 |
| transaction | 7 | sc-runtime | 5,919.25 | 108,000 | 0 | 20.089139 | 5,376.04 |
| transaction | 8 | sc-runtime | 8,891.77 | 88,000 | 0 | 20.059525 | 4,386.94 |
| transaction | 8 | atm-core | 14,863.46 | 262,000 | 0 | 20.055591 | 13,063.69 |
| transaction | 9 | atm-core | 18,580.95 | 356,000 | 0 | 20.011302 | 17,789.95 |
| transaction | 9 | sc-runtime | 12,335.83 | 181,000 | 0 | 20.038601 | 9,032.57 |

Every displayed row has `admitted == completed == rows_found`. Collected 40 of 40 predeclared samples. Raw interval rates, samples and unchanged stderr are retained in [the campaign evidence](../../../crates/sc-runtime-db-sqlite/examples/workload/results/20261205T193350Z-rand-m5). Stderr contains 0 bytes. No measured run was discarded or rerun.

## Build and reproduction

The sc-runtime harness depends on `sc-runtime-db-sqlite` and `sc-storage` with `default-features = false, features = ["async"]`. Captured Cargo metadata confirms exactly `async` and no `test-util`. This avoids the crate example’s dev-self edge, which would enable test budgets. The reference harness depends on the pinned ATM crates with their normal empty feature sets. The source/workload is shared; no production deadline was lengthened for measurement.

After measurement, Ruff formats the campaign runner with an identical Python AST; the exact measured runner is retained as `measured-campaign.py.txt`. The measured library source and binaries are unchanged. This report names the measured source snapshot, not the later formatting/evidence commit.

The exact external manifests and locks are retained as `runtime-manifest.txt`, `runtime-lock.txt`, `reference-manifest.txt` and `reference-lock.txt`, with the reference adapter in `reference-probe.rs.txt`. The only reference-adapter path adaptation is its `include_str!` source citation. `preflight.json` records source environment and SHA-256 binary/manifest/lock hashes; `feature-metadata.json` preserves the selected feature nodes. Build stdout and stderr are in the build logs.

```sh
CARGO_BUILD_JOBS=4 cargo +1.98.1 build --release --locked --manifest-path <harness>/Cargo.toml
python3 crates/sc-runtime-db-sqlite/examples/workload/campaign.py \
  --runtime <runtime-probe> --reference <reference-probe> \
  --runtime-source <clean-measured-source> --reference-source <clean-reference-source> \
  --output <new-campaign.json> > <new-samples.jsonl> 2> <new-stderr.log>
```

The shared workload SHA-256 is `2a6f44bc14d65a928ab286c6187c63a7d5199271f7fd477b1e59a15769eb95b1`. The examples/dev-dependency source copy adds zero production lines; package versions and checksums in the workspace lock are unchanged. Preflight load: `11:33  up 15:52, 3 users, load averages: 11.49 13.54 18.13`. No full workspace suite was running at campaign start; other developers were not frozen.

## Interpretation limits

- Owned reference backend omits LocalServiceRuntime forwarding.
- Reference retains envelope/projection/FTS work.
- Reference atomic operation includes a spawn_blocking hop.
- Read-fanout and mixed-read cases omitted to fit the 450-line scope.
- Transaction rates do not isolate Box allocation cost.

The baseline retains ATM schema/projection/FTS work whereas the generic SQLite adapter stores equivalent envelope content in its generic row table. This is the predeclared adapter comparison; it does not isolate the writer loop or allocator cost. Connection-setting source citations and observed WAL modes are in each raw sample; synchronous mode is not directly observed on the writer connection. This report proves this measured snapshot, not later source changes or the final phase head.
