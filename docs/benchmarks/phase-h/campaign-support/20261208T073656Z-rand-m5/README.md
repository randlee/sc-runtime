# Fresh release benchmark receipt

Measured source: `69320c25bc91a3e090450ec67cb6ab4b32ed42f5` on `atmbench@rand-m5`.
Selected tag: `benchmark-v0.5.0-rc.2`, annotated object `cd74b0c8556a831620035514047d9575196b1be9`; its peeled source was verified against origin. The old `benchmark-v0.5.0` object and source were unchanged.

Direct-host process-local environment: `SC_BENCHMARK_TAG=benchmark-v0.5.0-rc.2`, Rust/Cargo 1.98.1 via Rustup-first PATH, Xcode 26.6.0 and MacOSX26.5 SDK, `CARGO_BUILD_JOBS=4`, fresh `CARGO_TARGET_DIR` (see provenance). Both release probes were built with `cargo +1.98.1 build --release --locked --manifest-path ...`; manifests are `scripts/benchmark/hook/harness/Cargo.toml` and `scripts/benchmark/sqlite/runtime/Cargo.toml`. Build logs and binary checksums are retained. An initial SQLite build command used nonexistent `sqlite/harness/Cargo.toml`; that pre-sample setup failure and the corrected successful build are both retained. No campaign samples had run at that point.

Qualified reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`, clean source; existing reference executable SHA256 `6c98846450ce09dbe0c00d3d572fc7e8870216d5684cd822861e2407e7c716c9`.

## Host preparation and observed contention

Team heavy jobs were held by lead before fresh builds and throughout measurement. The six retained CPU intervals showed mediaanalysisd initially about110–116% CPU, then settling, and syspolicyd about9–14% after preparation; one interval showed Dolt about48%. These are observations, not a claim of zero background load or continuous CPU monitoring. Temporary Python PID15117 was confirmed absent before sampling.

Lead authorized a one-time preparation launch: SQLite with no arguments exits1 before database/sample creation; the hook executable runs its workload, so its full preparation JSON is retained separately as **warm-up, excluded from the authoritative campaign count**. This was a hypothesis that first launch might allow security assessment to settle, not a proven cause. No harness/source, cold/warm definition or sample database isolation was changed.

After reviewing all intervals, lead disposition `01M9A99BHJXP7NJ6MZDN37SZPA` and apyr GO `01M9A9AF7R4X8R3QKD29HYYK4Q` applied the established quiet rule (no team builds/tests/workloads, rather than no OS daemon CPU). No numeric quiet threshold was introduced. Sampling proceeded with observed OS contention retained. No services were killed, samples deleted, measurements adjusted or authoritative campaigns rerun. No further CPU monitoring was performed during measurement; ordinary progress reads only inspected retained samples.

## Authoritative serial measurements

Commands, on the direct controlled host with selected-tag environment:

```sh
just --justfile scripts/benchmark/justfile benchmark hook
just --justfile scripts/benchmark/justfile benchmark sqlite
```

Hook: `2026-12-08T07:36:56.032944Z` to `2026-12-08T07:37:01.348062Z`, exit0. Campaign `20261208T073656Z-rand-m5` measured 50 cold and 50 warm invocations per Monty, Python and process kind, all expected outputs. The current report retains aggregate values and the release gate checks the six hook medians.

SQLite: `2026-12-08T07:37:01.363897Z` to `2026-12-08T07:50:23.748024Z`, exit0. Campaign `20261208T073701Z-rand-m5` measured all 40 process samples in prescribed alternating paired order, zero errors, admitted=completed=persisted for every sample; raw stderr was empty. Write median159949.10615251242rows/s vs44936.58761481897reference, transaction median25594.73773272268rows/s vs20570.413840806847reference. Both pass140000/24000floors and reference checks. Measurement-end notice released the team workload hold immediately after completion.

The SQLite runner invoked its publisher with the same selected-tag environment. Its generated summary is retained here as `generated-sqlite-summary.md`; the prior dated `docs/benchmarks/phase-h/sqlite-write.md` remains available. Raw campaigns and duplicate HTML pages were removed from the current tree; Git history at `c15d2e0` retains the original files. `measurement-receipt.txt` and campaign stdout/stderr preserve the original execution records. `checksums.json` is the acquisition-time checksum snapshot: entries for removed files, and hashes for explanatory files edited later, describe that historical tree rather than the current tree.
