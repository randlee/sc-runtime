# SQLite writer corrections: paired write-rate campaign

Status: INCOMPLETE — stopped on arch-ai instruction relayed by run-lead01M9406ZPW6HYGYHCTCPF44W40. The completed write case is provisional. D5 will be measured once on final wave-6 code; this is not a campaign pass.

Measured source: `6b790307cfa12463cd5cc90dec459e0d1719fd84` (the landed `.161.4` outer-rollback and `.161.24` refused-delete corrections). Reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`. Host/account: `rand-m5` / `atmbench`. Rust: `rustc 1.98.1 (48a229cea 2026-09-01)`. Cargo profile: release, Rust 1.98.1, four build jobs. Both source checkouts were clean; harnesses and binaries were outside them.

The predeclared denominator is ten processes per side per case, alternating A/B then B/A on each repetition. Every process uses the identical shared workload: 512 callers, 1,000 rows per interval, two rows per transaction, at least ten intervals and at least twenty seconds. Each process rate is the median of its interval row-write rates; the campaign rate is the median of those ten process rates. The countermetrics are zero errors and equality of admitted, successful and persisted row counts in every process. Total rows divided by measured seconds is also shown as a diagnostic, not an acceptance criterion.

| Case | sc-runtime median row writes/s | atm-core median row writes/s | Comparison |
| --- | ---: | ---: | --- |
| write | 123,630.74 | 42,690.55 | PASS (2.896× reference) |

The runner retained `passed: false` and the SIGTERM exception after its active child was stopped. `operator-stop.json` records the authorized stop. Transaction samples remain in raw JSONL even though the interrupted case has no final aggregate. No result was discarded or rerun. The 46,000 writes/s floor applies to the write case; the paired transaction case also requires at least the reference median. Both cases require zero errors. Transaction row rates divide by two to obtain transactions/s.

| Case | Repetition | Side | Median row writes/s | Rows | Errors | Seconds | Rows/seconds |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| write | 0 | sc-runtime | 120,542.13 | 1,990,000 | 0 | 20.006388 | 99,468.23 |
| write | 0 | atm-core | 22,298.24 | 411,000 | 0 | 20.004491 | 20,545.39 |
| write | 1 | atm-core | 20,779.08 | 393,000 | 0 | 20.034113 | 19,616.54 |
| write | 1 | sc-runtime | 116,975.61 | 1,849,000 | 0 | 20.021454 | 92,350.94 |
| write | 2 | sc-runtime | 107,097.93 | 1,794,000 | 0 | 20.007100 | 89,668.17 |
| write | 2 | atm-core | 26,216.73 | 461,000 | 0 | 20.000470 | 23,049.46 |
| write | 3 | atm-core | 37,338.34 | 609,000 | 0 | 20.003389 | 30,444.84 |
| write | 3 | sc-runtime | 125,432.48 | 2,401,000 | 0 | 20.002010 | 120,037.94 |
| write | 4 | sc-runtime | 123,685.83 | 2,382,000 | 0 | 20.003683 | 119,078.07 |
| write | 4 | atm-core | 43,857.17 | 834,000 | 0 | 20.000142 | 41,699.70 |
| write | 5 | atm-core | 44,153.16 | 834,000 | 0 | 20.007070 | 41,685.26 |
| write | 5 | sc-runtime | 123,575.66 | 2,370,000 | 0 | 20.007565 | 118,455.19 |
| write | 6 | sc-runtime | 123,039.70 | 2,369,000 | 0 | 20.000579 | 118,446.57 |
| write | 6 | atm-core | 42,042.35 | 813,000 | 0 | 20.006725 | 40,636.34 |
| write | 7 | atm-core | 43,538.36 | 828,000 | 0 | 20.008153 | 41,383.13 |
| write | 7 | sc-runtime | 125,572.27 | 2,422,000 | 0 | 20.006625 | 121,059.90 |
| write | 8 | sc-runtime | 125,020.51 | 2,408,000 | 0 | 20.001480 | 120,391.09 |
| write | 8 | atm-core | 44,373.94 | 847,000 | 0 | 20.006515 | 42,336.21 |
| write | 9 | atm-core | 43,338.75 | 822,000 | 0 | 20.012997 | 41,073.31 |
| write | 9 | sc-runtime | 125,311.33 | 2,416,000 | 0 | 20.003471 | 120,779.04 |
| transaction | 0 | sc-runtime | 25,324.95 | 487,000 | 0 | 20.022443 | 24,322.71 |
| transaction | 0 | atm-core | 17,692.79 | 337,000 | 0 | 20.030362 | 16,824.46 |
| transaction | 1 | atm-core | 15,395.31 | 304,000 | 0 | 20.011329 | 15,191.39 |
| transaction | 1 | sc-runtime | 4,796.91 | 107,000 | 0 | 20.147688 | 5,310.78 |
| transaction | 2 | sc-runtime | 7,114.21 | 122,000 | 0 | 20.024367 | 6,092.58 |
| transaction | 2 | atm-core | 14,076.06 | 266,000 | 0 | 20.011660 | 13,292.25 |
| transaction | 3 | atm-core | 13,173.62 | 243,000 | 0 | 20.026579 | 12,133.87 |
| transaction | 3 | sc-runtime | 19,937.30 | 135,000 | 0 | 20.108832 | 6,713.47 |
| transaction | 4 | sc-runtime | 4,899.45 | 71,000 | 0 | 20.141984 | 3,524.98 |
| transaction | 4 | atm-core | 14,528.39 | 281,000 | 0 | 20.055732 | 14,010.96 |
| transaction | 5 | atm-core | 16,182.47 | 310,000 | 0 | 20.024351 | 15,481.15 |
| transaction | 5 | sc-runtime | 6,623.08 | 84,000 | 0 | 20.114303 | 4,176.13 |
| transaction | 6 | sc-runtime | 7,831.27 | 75,000 | 0 | 20.013566 | 3,747.46 |
| transaction | 6 | atm-core | 15,363.31 | 296,000 | 0 | 20.044681 | 14,767.01 |
| transaction | 7 | atm-core | 15,274.91 | 293,000 | 0 | 20.018085 | 14,636.76 |
| transaction | 7 | sc-runtime | 5,920.33 | 83,000 | 0 | 20.133924 | 4,122.40 |

Every displayed row has `admitted == completed == rows_found`. Collected 36 of 40 predeclared samples. Raw interval rates, samples and unchanged stderr are retained in [the campaign evidence](../../../crates/sc-runtime-db-sqlite/examples/workload/results/20261205T204952Z-rand-m5). Stderr contains 0 bytes. No measured run was discarded or rerun.

## Build and reproduction

The sc-runtime harness depends on `sc-runtime-db-sqlite` and `sc-storage` with `default-features = false, features = ["async"]`. Captured Cargo metadata confirms exactly `async` and no `test-util`. This avoids the crate example’s dev-self edge, which would enable test budgets. The reference harness depends on the pinned ATM crates with their normal empty feature sets. The source/workload is shared; no production deadline was lengthened for measurement.

The exact external manifests and locks are retained as `runtime-manifest.txt`, `runtime-lock.txt`, `reference-manifest.txt` and `reference-lock.txt`, with the reference adapter in `reference-probe.rs.txt`. The only reference-adapter path adaptation is its `include_str!` source citation. `preflight.json` records source environment and SHA-256 binary/manifest/lock hashes; `feature-metadata.json` preserves the selected feature nodes. Build stdout and stderr are in the build logs.

```sh
CARGO_BUILD_JOBS=4 cargo +1.98.1 build --release --locked --manifest-path <harness>/Cargo.toml
python3 crates/sc-runtime-db-sqlite/examples/workload/campaign.py \
  --runtime <runtime-probe> --reference <reference-probe> \
  --runtime-source <clean-measured-source> --reference-source <clean-reference-source> \
  --output <new-campaign.json> > <new-samples.jsonl> 2> <new-stderr.log>
```

The shared workload SHA-256 is `2a6f44bc14d65a928ab286c6187c63a7d5199271f7fd477b1e59a15769eb95b1`. The correction pair adds 64 SQLite production lines (3,199 to 3,263); sc-storage stays at 684. The unchanged probe and workload come from clean pushed snapshot `296c2bf3fa6c871b62532d4e9f712dd4f2340f36`; only its backend dependency paths select the landed source. The probe source citation was checked byte-identical to the landed shared_db.rs. The ATM binary is reused byte-for-byte from the earlier controlled campaign, with its hash, original build log, source, manifest and lock retained. Preflight load: `12:49  up 17:08, 3 users, load averages: 7.31 8.11 11.39`. No full workspace suite was running at campaign start; other developers were not frozen.

## Interpretation limits

- Owned reference backend omits LocalServiceRuntime forwarding.
- Reference retains envelope/projection/FTS work.
- Reference atomic operation includes a spawn_blocking hop.
- Read-fanout and mixed-read cases omitted to fit the 450-line scope.
- Transaction rates do not isolate Box allocation cost.

The earlier `.54` snapshot measured 123,778.1480 runtime writes/s and 23,322.3542 transaction row writes/s. These are context from a different snapshot/campaign, not a causal isolation or a new regression threshold. This campaign applies the unchanged acceptance criteria to the landed corrections.

The baseline retains ATM schema/projection/FTS work whereas the generic SQLite adapter stores equivalent envelope content in its generic row table. This is the predeclared adapter comparison; it does not isolate the writer loop or allocator cost. Connection-setting source citations and observed WAL modes are in each raw sample; synchronous mode is not directly observed on the writer connection. This report proves this measured snapshot, not later source changes or the final phase head.
