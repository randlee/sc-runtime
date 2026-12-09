# Phase H benchmark run receipt, 2026-12-07

These logs, preflight JSON and measurement state were captured for the
controlled hook and SQLite run on `atmbench@rand-m5` on 2026-12-07. The
preflight records measured sc-runtime commit
`48f8ed02a4fc0c22bad8226768f141f639094c3b`. The acquisition commands
were `just --justfile scripts/benchmark/justfile benchmark hook` and
`just --justfile scripts/benchmark/justfile benchmark sqlite`. The files
preserve build, host and execution context for the campaign JSON and raw
samples recorded in Git history at `95e7857`. The original `publish.log`
names those historical files; they are absent from the current tree. The
current report JSON under
`site/reports/benchmark/data/` retains the measured values.
