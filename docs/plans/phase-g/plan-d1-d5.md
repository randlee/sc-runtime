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
| 4a (run-4v9v) | D2 | Filtered read `read_where` on the extension trait `StorageQuery<T>` | REQ-STO-0012 | sc-cron lists, pages and looks up schedules without reading the whole table | **about +95** | Estimate from the abandoned wave's code. The filter types of develop (`query.rs`, 139 lines) stay; the method moves from the base trait to the extension. SQLite: one function builds the WHERE text with every value bound as a parameter (43); the read adds ORDER BY the order column then the key columns, and LIMIT, on a reader worker (15); adapter method (11); the same read on the transaction handle (25). Part may already be inside item 2's +93. |
| 4b (run-jt55) | D2 | `count` on `StorageQuery<T>` | REQ-STO-0012 | A count of the rows that meet a filter, without reading them | **about +30** | Estimate. `SELECT COUNT(*)` with the WHERE builder of 4a, on a reader worker (8); result (6); adapter method (3); on the transaction handle (11). |
| 4c (run-qi3a) | D2 | `delete` by key on `StorageQuery<T>` | REQ-STO-0012 | An application can remove a row | **about +40** | Estimate. One `DELETE ... WHERE` key columns, sent through the writer channel like a write, returns whether a row was removed (15); adapter method (7); on the transaction handle (15, not built before). |
| 5 (run-eqhr) | D3 | Atomic unit: `AtomicStorage`, the handle with `read` and `write`, retry on conflict | REQ-STO-0003, REQ-DBSQ-0025 | sc-cron's read-check-write commits or rolls back as one | **+120** in `sc-storage`, **up to +524** in the SQLite crate | 120 is an estimate of the handle without insert, read-only mode and the unfinished-call rule; 524 is what the abandoned wave built with them. A version on the copy's own `with_transaction` is unknown: one day of reading gives the number. |
| 6 (run-qtgj) | D4 | sc-cron on `Storage<CronRow>`: `ScheduleStore` becomes async, the bundled store implements it over the storage traits, the three SQLite files are deleted | REQ-CRON-0001, -0004, -0020, -0021, NFR-CRON-0001, -0002 | sc-cron opens no database and links no SQLite; beads-cache hands cron its own database | **about −1,000** | estimate: `sqlite.rs` 865 + `sqlite_scope.rs` 292 + `sqlite_schema.rs` 138 leave (−1,295, measured); the new store is held to 300 or fewer, a target, not a measurement. Not built. The abandoned wave's version, which kept the sync trait and added a second path, measured +155. |
| 7 (run-twly) | D5 | Write-rate proof against atm-core | NFR-DBSQ-0001 | 46,000 writes/s or better, zero errors, no slower than atm-core, on the controlled host | **0** production | The probe is test code: 605 lines as drafted for four cases; a write-only version is an estimated 470. |
| 8 (run-6yee) | D2 | `BlockingStorage<T>` on SQLite under the cargo feature `blocking` | REQ-STO-0005, REQ-DBSQ-0022 | A consumer without an async runtime uses the blocking trait; a consumer with one uses the async trait. Two implementations, neither wraps the other. | **about +60** | Estimate: the async twin measured 57. It sits on the copied code's own blocking calls. `sc-storage`: 0, the trait and the feature exist on develop. |
| 9 (run-y80p) | template | Generated apps store only through the new storage | REQ-RUN-0333 | A new app gets SQLite or Postgres/MySQL through the new adapters, and cron as an option on the app's database | **unknown** | The first task counts what the template holds today and whether template files count as production lines. |

## Sum of items 1 to 7

| | Change against 16,203 |
|---|---|
| Items 1 to 4c | +2,777 to +2,823 |
| Item 5 | +120 to +644 |
| Item 6 | about −1,000 |
| Item 8 | about +60 |
| **Total without item 9** | **about +1,960 to +2,530**, so 18,160 to 18,730 lines |

The copy is the largest part. Without item 1 the range is from 460 lines removed to 110 added. Item 9 has no figure yet.

## Decisions (Rand, 4 Dec)

1. **Sync and async storage.** "async and sync are 2 different implementations. Use trait associated with feature flag used." `sc-storage` keeps the feature `async` with `Storage<T>` and the feature `blocking` with `BlockingStorage<T>`; SQLite implements each on the copied code's own calls (item 8). sc-cron uses the async trait, as atm-core's cron does, so `ScheduleStore` is async in 0.5.0 (item 6).
2. **Table creation.** The application runs the create statements. sc-cron ships the create statement of its table as text.
3. **Delete, filter and count.** In the plan, as an extension trait over the base (items 4a, 4b, 4c).
4. **Generated apps.** Their only storage is the new storage (item 9).
5. **sc-cron is an independent crate layered on sc-runtime; a new app can add the cron option.** This is how the records already stand: no sc-runtime crate depends on sc-cron except `sc-cron-commands`, and a generated daemon names it only as the optional `cron` dependency. sc-cron's one new dependency is `sc-storage`, the trait crate.

## Not decided

- **Dead copied code.** The abandoned wave removed 581 lines of the copy that nothing reached. That touches the pinned write path and needs a benchmark run, so it is not in this list; it belongs to D7 with its own figure.

## Not known

- Item 5 on SQLite: the smallest version. This is the largest unknown and reading the copy's `with_transaction` removes it.
- Item 9: no figure.
- Item 6: whether 300 lines hold; whether making the trait async changes more of `worker.rs` and `scheduler/` than it removes.
- Whether sc-cron's existing tests of cooperative shutdown can be kept as written once the SQLite hooks they drive are gone.
