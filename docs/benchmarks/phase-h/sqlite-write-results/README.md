# Phase H SQLite build receipts

These directories keep runtime checksums for campaigns acquired
with `just --justfile scripts/benchmark/justfile benchmark sqlite` on
`atmbench@rand-m5`. The 2026-12-07 campaign measured commit
`48f8ed02a4fc0c22bad8226768f141f639094c3b`; the 2026-12-08 campaign
measured commit `69320c25bc91a3e090450ec67cb6ab4b32ed42f5` (the latter
records the host as `rand-m5.local`). The raw campaign JSON, samples and
stderr remain in Git history at `95e7857` and `c15d2e0`; revision 4 of each
report JSON retains the recorded run medians and row accounting, without
per-interval rates. The
2026-12-08 command and host receipt are also recorded in
[the campaign support README](../campaign-support/20261208T073656Z-rand-m5/README.md).
