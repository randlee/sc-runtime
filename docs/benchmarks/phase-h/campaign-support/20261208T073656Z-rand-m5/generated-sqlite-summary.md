# Phase H SQLite write benchmark

Source: `69320c25bc91a3e090450ec67cb6ab4b32ed42f5`. Reference: atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.

Write median: 159949.11 rows/s; reference: 44936.59 rows/s. Transaction median: 25594.74 rows/s; reference: 20570.41 rows/s.

Zero errors and admitted = completed = persisted for all samples. The raw campaign and samples remain in Git history at `c15d2e0`; the [current report JSON](../../../../../site/reports/benchmark/data/sqlite/20261208T073701Z-rand-m5-report-4.json) retains recorded run values and accounting.
