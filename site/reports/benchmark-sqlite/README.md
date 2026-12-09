# SQLite campaign evidence

These campaign JSON files and original HTML reports were acquired on
`atmbench@rand-m5` with `just --justfile scripts/benchmark/justfile benchmark sqlite`.
The campaigns are `20261207T163841Z-rand-m5` (2026-12-07, measured commit
`48f8ed02a4fc0c22bad8226768f141f639094c3b`) and
`20261208T073701Z-rand-m5` (2026-12-08, measured commit
`69320c25bc91a3e090450ec67cb6ab4b32ed42f5`). The JSON files link to
the raw campaign and sample files under `docs/benchmarks/phase-h/`. They
preserve the published measurements used to check SQLite throughput and
accounting in the benchmark report and release gate.
