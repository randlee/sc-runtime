# Phase-g plan items for the SQLite + sc-cron path (D1 to D5)

pyr, 4 Dec 2026, bead run-m9jg. For arch-ai's review and Rand's approval. It follows the records on this branch and the approved intent (`intent.md`, deliverables D1 to D5). The items are not approved and no code is written until they are. Items for D6 (sqlx) and D7 (removals) follow separately.

**Counter:** sc-lint `prod` (tests excluded). **Baseline:** `origin/develop` `238e76c`, 16,203 lines. Every figure is a change against that baseline.

**Basis:** *measured* = counted by the tool on a commit that exists; *estimate* = read from source, not built; *unknown* = no number, with what would give one.

## Items

| # (bead) | Deliverable | Item | Records | What you get | Lines | Basis |
|---|---|---|---|---|---|---|
| 1 (run-hl4j) | D1 | Replace the 0.4.0 SQLite writer with the atm-core copy (`4aee24a`) | REQ-DBSQ-0020, -0021, -0023, -0024, -0026, -0027 | atm-core's writer, reader pool and connection policy in this repository | **+2,419** (2,971 in, 552 out) | measured |
| 2 (run-2ma1) | D2 | `Storage<T>` on the copy: `read`, `read_all`, `write` | REQ-STO-0001, -0002, REQ-DBSQ-0022 | Any row type stored on SQLite through one trait | **+93** | measured on the abandoned wave (bead sqlite.31), which also carried filtered reads; a smaller surface should cost less |
| 3 (run-8zxd) | D2 | Typed storage errors on SQLite | REQ-STO-0004, REQ-DBSQ-0024, -0028 | A caller tells a constraint from a timeout; no atm-core wording reaches a caller | **+100 to +146** | measured: +61, +38, +37, +10 on four beads |
| 4 (run-4v9v) | D2 | Filtered read, count and delete by key as an extension trait `StorageQuery<T>` over the base | REQ-STO-0012 | sc-cron lists, pages and looks up schedules without reading the whole table; an application can remove a row | **0 to +40** | The filter types exist on develop (`query.rs`, 139 lines, measured) and stay; they move from the base trait to the extension. The SQLite side of the filtered read is inside item 2's +93. Delete on SQLite and on the transaction handle is an estimate of up to 40. Added on Rand's instruction of 4 Dec; the earlier draft removed the 139 lines. |
| 5 (run-eqhr) | D3 | Atomic unit: `AtomicStorage`, the handle with `read` and `write`, retry on conflict | REQ-STO-0003, REQ-DBSQ-0025 | sc-cron's read-check-write commits or rolls back as one | **+120** in `sc-storage`, **up to +524** in the SQLite crate | 120 is an estimate of the handle without insert, read-only mode and the unfinished-call rule; 524 is what the abandoned wave built with them. A version on the copy's own `with_transaction` is unknown: one day of reading gives the number. |
| 6 (run-qtgj) | D4 | sc-cron on `Storage<CronRow>`: `ScheduleStore` becomes async, the bundled store implements it over the storage traits, the three SQLite files are deleted | REQ-CRON-0001, -0004, -0020, -0021, NFR-CRON-0001, -0002 | sc-cron opens no database and links no SQLite; beads-cache hands cron its own database | **about −1,000** | estimate: `sqlite.rs` 865 + `sqlite_scope.rs` 292 + `sqlite_schema.rs` 138 leave (−1,295, measured); the new store is held to 300 or fewer, a target, not a measurement. Not built. The abandoned wave's version, which kept the sync trait and added a second path, measured +155. |
| 7 (run-twly) | D5 | Write-rate proof against atm-core | NFR-DBSQ-0001 | 46,000 writes/s or better, zero errors, no slower than atm-core, on the controlled host | **0** production | The probe is test code: 605 lines as drafted for four cases; a write-only version is an estimated 470. |

## Sum of items 1 to 7

| | Change against 16,203 |
|---|---|
| Items 1 to 4 | +2,612 to +2,698 |
| Item 5 | +120 to +644 |
| Item 6 | about −1,000 |
| **Total** | **about +1,730 to +2,340**, so 17,930 to 18,540 lines |

The copy is the whole increase. Without item 1 the path removes about 80 to 690 lines.

## Decisions the items depend on

1. **`ScheduleStore` becomes async (item 6).** It breaks a trait published in sc-cron 0.4.0; the template names it 8 times. It keeps custom stores and one seam. The alternative keeps the sync trait and costs +155 instead of about −1,000.
2. **Who creates sc-cron's table (item 6).** The draft record has sc-cron ship the create statement as text and the application run it. The PRD leaves table ownership open.
3. **Delete, filter and count (item 4).** Decided by Rand on 4 Dec: in the plan. They are recorded as an extension trait over the base (PRD-STO-5), so the base stays read and write (PRD-STO-1). The filter is a list of conditions that all hold; there is no `or`, join or partial update.
4. **Dead copied code.** The abandoned wave removed 581 lines of the copy that nothing reached. That touches the pinned write path and needs a benchmark run, so it is not in this list; it belongs to D7 with its own figure.

## Not known

- Item 5 on SQLite: the smallest version. This is the largest unknown and reading the copy's `with_transaction` removes it.
- Item 6: whether 300 lines hold; whether making the trait async changes more of `worker.rs` and `scheduler/` than it removes.
- Whether sc-cron's existing tests of cooperative shutdown can be kept as written once the SQLite hooks they drive are gone.
