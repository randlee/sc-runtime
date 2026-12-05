# Phase-g plan: SQLite storage, sc-cron on it, generated apps (D1 to D5)

pyr, 4 Dec 2026, bead run-m9jg. For arch-ai's review and Rand's approval. It follows the records on this branch and the approved intent (`intent.md`). No code is written until Rand approves it. Postgres/MySQL (D6) and removals (D7) follow separately.

**Counter:** sc-lint `prod` (tests excluded). **Baseline:** `origin/develop` `238e76c`, 16,203 lines.

**Basis of a figure:** *measured* = counted by the tool on a commit that exists; *estimate* = read from source, not built.

**Cherry-pick sources.** All commits below are on `origin`. The branches are `wave/phase-g-w3r` (head `c2948be`, storage and SQLite) and `wave/phase-g-w1r-cron9` (head `921ccdc`, sc-cron). "Take" means cherry-pick; "adapt" lists what must change after the pick; "leave" lists what the records no longer ask for.

## Decided by Rand, 4 Dec evening

1. **Item 6b, bundled blocking cron store: built.** Rand: "I do not have an issue with feature flagged sync schedule-store implementing cron storage as long as it aligns with feature flagged sync-storage generic trait". So `BlockingCronStorage` is written over `BlockingStorageQuery<CronRow> + BlockingAtomicStorage` (item 8's traits), behind the feature `blocking`. It names no SQLite type and opens no connection. About +930, estimate.
2. **Item 6, public async trait: the picked `AsyncStore`, made public as it is.** 0 lines. No `AsyncScheduleStore` is written. REQ-CRON-0020 names `AsyncStore` (change sent to run-lead).
3. **Test code does not count as production.** Rand: "Test code should be attributed to not count for production line counts". The conformance suite is attributed as test code. How: each conformance file starts with `#![cfg(any(test, feature = "conformance"))]`. The tool today marks a whole file as test only for the exact line `#![cfg(test)]`, so until the tool reads the longer form the files are listed under `[line_counts.exclusions]` in `sc-lint.toml` with this ruling as the reason. Tool change requested from arch-ai.

## Trial pick (pyr, 4 Dec)

Every commit below was cherry-picked in a detached scratch worktree on `integrate/phase-g` (`c4d15d0`), in this order, the only order tried: `4aee24a`, `3494e17`, `b98c850`, `07cdd62`, `2f3e118`, `8c12261`, `96f8985`, `49b09f4`, `fb0924c`, `f0cff44`, `5eba89a`, `e65dde6`, `752438a`, `f84215e`, `8cb9421`, `921ccdc`, `22a9129`, `fdb3192`. Nothing was pushed, built or tested.

| Result | Commits |
|---|---|
| Clean | `4aee24a`, `3494e17`, `b98c850`, `07cdd62`, `2f3e118`, `8c12261`, `49b09f4`, `5eba89a`, `f84215e`, `8cb9421`, `fdb3192` |
| Hunk conflicts, resolved to the picked side | `f0cff44` (three source files, two record files), `752438a` (one boundary manifest), `921ccdc` (CI workflow, one boundary manifest), `22a9129` (`Cargo.lock`) |
| Needs paths dropped or a file taken | `96f8985` and `e65dde6` (files of `sc-runtime-db-sqlx`, which is not on the base: D6), `fb0924c` (one test file absent on the base) |

**Measured on the tree with the 15 applied commits:** 20,255 lines (develop 16,203, so +4,052): `sc-runtime-db-sqlite` 3,851, `sc-storage` 905, `sc-cron` 9,826. `fb0924c` (+182 raw, mostly `error.rs`) is not in that figure.

**Base branch.** `integrate/phase-g` is 79 commits behind develop and 6 ahead: it already holds the phase-f-4 SQLite adapter (`eec2d8d` to `8f5c96b`), 1,664 lines in `sc-runtime-db-sqlite` against develop's 552. The copy (`4aee24a`) deletes those files. Develop must be merged into `integrate/phase-g` before the first item.

**Counted as production but test code.** The tool counts the conformance suite in `sc-storage` (behind the feature `conformance`) as production: 352 lines after item 5, and about as many again for the blocking form in item 8. Rand ruled that test code is not counted: see decision 3 above. The figures below leave the suite out.

## Decisions this plan rests on (Rand, 4 Dec)

1. Sync and async are separate traits, each behind a cargo feature, each in its own folder. sc-cron supports both. Nothing published is dropped without a replacement. sqlx gets no blocking form (it is an async library; a blocking form would wrap async code).
2. The application creates and updates tables from one management point; the scaffolding stubs and documents it.
3. Filtered read, count and delete are in, as an extension over the base.
   **Open conflict (5 Dec 22:07):** run-jhxb's record cut (pyr ruling under the 27-statement cap) keeps only `read_where` in REQ-STO-0012 and removes `count` and `delete`, because no D1-D5 production caller uses them (sc-cron at `921ccdc` calls only `read_where`). That contradicts this decision. arch-ai has asked Rand which stands. Items 4b and 4c (run-jt55, run-qi3a) are on hold, not closed, until he answers.
4. A generated app's only storage is the new storage. Generation produces a core with 0, 1 or 2 databases (REQ-RUN-0326); cron lands beside the app on that storage.
5. sc-cron is an independent crate layered on sc-runtime.

## Summary

| # | Bead | Item | Lines | Basis |
|---|---|---|---|---|
| 1 | run-hl4j | atm-core SQLite copy replaces the 0.4.0 writer | +2,419 | measured |
| 2 | run-2ma1 | `Storage<T>` on SQLite | +93 | measured |
| 3 | run-8zxd | Typed storage errors on SQLite | +100 to +146 | measured |
| 4a | run-4v9v | `StorageQuery<T>::read_where` | about +95 | estimate |
| 4b | run-jt55 | `StorageQuery<T>::count` | about +30 | estimate |
| 4c | run-qi3a | `StorageQuery<T>::delete` | about +40 | estimate |
| 5 | run-eqhr | Atomic unit (async) | +250 to +720 | 720 measured as picked (plus 352 of conformance suite the tool counts); 250 estimate for the trimmed form |
| 6 | run-qtgj | sc-cron async store on the storage traits | +199 | measured; the picked `AsyncStore` is made public, no new trait |
| 6b | run-c17v | sc-cron bundled blocking store on the blocking traits | about +930 | estimate; nothing measured |
| 7 | run-twly | Write-rate proof | 0 production | test code |
| 8 | run-6yee | Blocking traits and blocking SQLite | about +230 | estimate |
| 9 | run-y80p | Generated apps on the new storage, table management stub | unknown | first task measures |
| | | **Total without item 9** | **about +4,390 to +4,900** | 20,590 to 21,100 lines; conformance suite not counted. The spread is item 5 (250 to 720) and item 3 (100 to 146) |

**Correction to the earlier draft.** I estimated sc-cron at about −1,000 on the assumption that a new store fits in 300 lines. The store that was actually built on the cron wave measures 1,222 lines, so moving sc-cron costs +199 (measured), not −1,000. The earlier figure had no evidence behind it.

**Where the increase comes from:** the copy +2,419; blocking support (items 6b and 8) about +1,160; the atomic unit up to +706; everything else about +620.

**Row for Rand: item 6b (+930).** It is the largest item with no measurement. Options:

| Option | Lines | What you get |
|---|---|---|
| a. Blocking twin of the async cron store over the blocking storage traits (in the plan) | about +930 | A bundled sync store, as 0.4.0 has, on the app's database |
| b. Keep the 0.4.0 `SqliteScheduleStore` under `blocking` unchanged | 0 added, 1,295 stay | A bundled sync store that still opens its own connection and links rusqlite, against D4 |
| c. Ship the sync `ScheduleStore` trait only; a sync consumer supplies its own store | 0 | The sync trait and the scheduler over it; no bundled sync store. beads-cache already has its own sync store (230 lines). |

**Finding since the first draft.** At `921ccdc` the published sync trait `ScheduleStore` still works for a consumer's own sync store at no added lines: a private trait `AsyncStore` in `src/async_store.rs` has `impl<S: ScheduleStore + 'static> AsyncStore for S` beside `impl AsyncStore for CronStorage`. What 0.4.0 has and item 6 removes is only the bundled sync store. So option c breaks nobody who brings a store, and breaks a consumer that used `SqliteScheduleStore` directly. Rand chose option a (decision 1 at the top).

**Row for Rand: item 6, public async trait.** (a) Make the picked `AsyncStore` public as it is (`fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply`, one `Request` variant per operation), 0 lines, and REQ-CRON-0020 names it. (b) Write `AsyncScheduleStore` with one `async fn` per `ScheduleStore` method, about +60. Rand chose (a).

---

## Item 1 (run-hl4j): atm-core SQLite copy

**Records:** REQ-DBSQ-0020, -0021, -0023, -0024, -0026, -0027. **Lines:** +2,419 (2,971 in, 552 out), measured.

**Take:** `4aee24a` (the copy, atm-core `08db61f4`), `b98c850` (rustfmt of the copied files only).

**Leave:** `060f0f8` (removes 889 lines of copied code that nothing reached). It touches the pinned write path and needs a benchmark run first; it belongs to D7.

**Public surface after the item** (types come with the copy; only these are exported):

```rust
pub struct SharedDb;                       // Clone
impl SharedDb {
    pub fn new(path: &Path, observer: Arc<dyn SqliteObservability>, config: SharedReadPoolConfig)
        -> Result<SharedDb, StorageError>;
    pub fn open_in_memory_with_observability(observer: Arc<dyn SqliteObservability>)
        -> Result<SharedDb, StorageError>;
}
pub struct SharedReadPoolConfig;           // Default
pub trait SqliteObservability: Send + Sync { fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), StorageError>; }
pub struct SqliteObservabilityEvent { /* as copied */ }
pub enum SqliteObservabilityOutcome { /* as copied */ }
```

**Adapt:** the copy exports `AtmError`, `AtmErrorCode`, `ReadLaneError` and the reader metrics types from `lib.rs`; those exports are removed (item 3 replaces the error type at the boundary).

## Item 2 (run-2ma1): `Storage<T>` on SQLite

**Records:** REQ-STO-0001, -0002, REQ-DBSQ-0022. **Lines:** +93, measured on `07cdd62`.

**Take:** `07cdd62` (`async_impl/mod.rs`, `writer/ops.rs` row operations). It carries `read_where`, `count` and `delete` on the base trait.

**Adapt:** move those three methods out of the `Storage<T>` implementation into the `StorageQuery<T>` implementation (items 4a to 4c); put the file behind the crate feature `async`.

**Signatures** (`sc-storage/src/async_impl/mod.rs`; `StorageRow`, `StorageValue`, `StorageError`, `StorageErrorKind` exist on develop and do not change):

```rust
pub trait Storage<T: StorageRow>: Send + Sync {
    fn read(&self, key: &[StorageValue]) -> impl Future<Output = Result<Option<T>, StorageError>> + Send;
    fn read_all(&self) -> impl Future<Output = Result<Vec<T>, StorageError>> + Send;
    fn write(&self, row: &T) -> impl Future<Output = Result<(), StorageError>> + Send;
}
impl<T: StorageRow> Storage<T> for SharedDb { /* 07cdd62 */ }
```

## Item 3 (run-8zxd): typed storage errors on SQLite

**Records:** REQ-STO-0004, REQ-DBSQ-0028 (REQ-DBSQ-0024 retired at `d66ea3f`). **Lines:** +100 to +146, measured across the commits below.

**Take:** `2f3e118` (classify failures at the boundary), `fb0924c` (translate copied errors into the SQLite contract), `49b09f4` (unavailable), `96f8985` (constraint violations), `f0cff44` (admission and statement failures).

**Leave:** `46bfc06` and `f1531d4` are removals inside the copy; they go with D7.

**New items:** none public. `StorageError` and `StorageErrorKind` exist on develop. Three codes are added as constants: `DBSQ.OPEN`, `DBSQ.SQLITE`, `DBSQ.DEADLINE_EXCEEDED`.

## Items 4a, 4b, 4c (run-4v9v, run-jt55, run-qi3a): filtered read, count, delete

**Record:** REQ-STO-0012 (at `d66ea3f` it holds `read_where` only; 4b and 4c on hold, see decision 3). **Lines:** about +95, +30, +40, estimates. Part of 4a and 4b may already be inside item 2's +93.

**Take:** nothing new to pick; the code is in `07cdd62` (item 2) and on develop (`sc-storage/src/query.rs`, 139 lines: `Filter`, `Condition`, `Order`, `FilterOperator`, unchanged).

**New trait** (`sc-storage/src/async_impl/mod.rs`):

```rust
pub trait StorageQuery<T: StorageRow>: Storage<T> {
    fn read_where(&self, filter: &Filter, order: &Order, limit: NonZeroU32)
        -> impl Future<Output = Result<Vec<T>, StorageError>> + Send;                          // 4a
    fn count(&self, filter: &Filter) -> impl Future<Output = Result<u64, StorageError>> + Send;   // 4b
    fn delete(&self, key: &[StorageValue]) -> impl Future<Output = Result<bool, StorageError>> + Send; // 4c
}
impl<T: StorageRow> StorageQuery<T> for SharedDb { /* methods from 07cdd62 */ }
```

**SQLite, from `07cdd62` `writer/ops.rs`:**
- 4a: `fn filter_sql(filter: &Filter) -> Result<(String, Vec<StorageValue>), _>` builds the WHERE text with every value bound; `ReadKind::Where(Filter, Order, u32)` adds `ORDER BY` the order column then the key columns, and `LIMIT`; runs on a reader worker.
- 4b: `ReadKind::Count(Filter)` runs `SELECT COUNT(*)` with `filter_sql`.
- 4c: `WriteOp::delete::<T>(key)` goes through the writer channel and returns the changed-row count.

**On the transaction handle** (item 5): `read_where` and `count` exist in `3494e17`; `delete` is new (about 15 lines).

## Item 5 (run-eqhr): atomic unit, async

**Records:** REQ-STO-0003, REQ-DBSQ-0022 (REQ-DBSQ-0025 retired at `d66ea3f`). **Lines:** +706 as built (sc-storage 182, SQLite 524), measured; about +250 for the trimmed form, estimate.

**Take:** `3494e17` (the contract in `sc-storage`: `async_impl/transaction.rs`, `transaction.rs`), `8c12261` (SQLite: `async_impl/transaction.rs`, `transaction.rs`, `transaction/bridge.rs`, `reply.rs`), `5eba89a` (keep the abort cause after a read rolls back), `e65dde6` (roll back when a write future is dropped).

**Leave or remove after the pick** (the records no longer ask for them): `Transaction::insert` and `TransactionDriver::insert`; `TransactionMode` and the read-only mode; the `STO.INCOMPLETE_OPERATION` rule; `f7b53c9` (savepoint errors).

**First task:** read the copy's own `SharedDb::with_transaction` and say whether the async atomic unit can sit on it in place of the 524 lines of bridge code. That decides between +250 and +706.

**Signatures** (`sc-storage`):

```rust
#[non_exhaustive] pub struct TransactionSpec { /* name */ }
impl TransactionSpec { pub fn new(name: impl Into<String>) -> Self; pub fn name(&self) -> &str; }

pub type TransactionFuture<'a, R> = Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>;

pub trait AtomicStorage: Send + Sync {
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F)
        -> impl Future<Output = Result<R, StorageError>> + Send
    where R: Send, F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send;
}

pub struct Transaction<'t> { /* driver: &'t mut dyn TransactionDriver */ }
impl Transaction<'_> {
    pub async fn read<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    pub async fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    pub async fn read_where<T: StorageRow>(&mut self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
    pub async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
    pub async fn delete<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<bool, StorageError>;
}

pub trait TransactionDriver: Send {          // what an adapter implements; as in 3494e17 less insert, plus delete
    fn read<'a>(&'a mut self, row: RowDescription, key: &'a [StorageValue]) -> TransactionFuture<'a, Option<Vec<StorageValue>>>;
    fn write<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn read_where<'a>(&'a mut self, row: RowDescription, filter: &'a Filter, order: &'a Order, limit: NonZeroU32) -> TransactionFuture<'a, Vec<Vec<StorageValue>>>;
    fn count<'a>(&'a mut self, row: RowDescription, filter: &'a Filter) -> TransactionFuture<'a, u64>;
    fn delete<'a>(&'a mut self, row: RowDescription, key: &'a [StorageValue]) -> TransactionFuture<'a, bool>;
}
pub struct RowDescription { pub table: &'static str, pub columns: &'static [&'static str], pub key_columns: &'static [&'static str] }

impl AtomicStorage for SharedDb { /* 8c12261 */ }
```

## Item 6 (run-qtgj): sc-cron async store on the storage traits

**Records:** REQ-CRON-0001, -0004, -0020, -0021, NFR-CRON-0001. **Lines:** about +260: +199 measured at `921ccdc` (sc-cron 9,826 against 9,627: the three SQLite files leave, −1,295; `storage/` arrives, +1,222; `worker.rs` +40), plus about +60 for the new trait, estimate.

**Take, in order, from `wave/phase-g-w1r-cron9`:** `752438a` (move scheduling storage to the storage traits; deletes `sqlite.rs`, `sqlite_scope.rs`, `sqlite_schema.rs`), `f84215e` (scoped read errors, damaged database), `8cb9421` (consumer suite), `921ccdc` (create statements per engine).

**Adapt:**
- Move `src/storage/` to `src/async_impl/` and put it behind the feature `async`.
- `CronStorage` calls `read_where` and `count` on the base trait; change the bounds to `StorageQuery<CronRow>`.
- Add the trait below and implement it for `CronStorage`; the scheduler worker takes `AsyncScheduleStore`.
- `schema.rs` already ships `SQLITE_SCHEMA`, `POSTGRES_SCHEMA`, `MYSQL_SCHEMA` as text; sc-cron runs none of them.

**Items** (from `921ccdc` unless marked new):

```rust
pub struct CronRow { /* one field per column of sc_cron_schedule */ }
impl StorageRow for CronRow { /* table "sc_cron_schedule", key ["id"] */ }

pub const SQLITE_SCHEMA: &str;  pub const POSTGRES_SCHEMA: &str;  pub const MYSQL_SCHEMA: &str;

pub struct CronStorage;
impl CronStorage {
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where A: StorageQuery<CronRow> + AtomicStorage + Send + Sync + 'static;   // bound adapted
}

// new: the async twin of the published ScheduleStore
pub trait AsyncScheduleStore: Send + Sync {
    fn limits(&self) -> ScheduleLimits;
    async fn create(&self, schedule: &NewSchedule, created_at: Timestamp) -> Result<Schedule, CronError>;
    async fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError>;
    async fn list_active(&self) -> Result<Vec<Schedule>, CronError>;
    async fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError>;
    async fn record_run(&self, id: ScheduleId, generation: Generation, at: Timestamp, outcome: &RunOutcome) -> Result<bool, CronError>;
    async fn set_next(&self, id: ScheduleId, generation: Generation, next_run_at: Timestamp) -> Result<bool, CronError>;
    async fn stop(&self, id: ScheduleId, generation: Generation, at: Timestamp, reason: &str) -> Result<bool, CronError>;
    async fn disable(&self, id: ScheduleId, generation: Generation, at: Timestamp, reason: &str) -> Result<bool, CronError>;
    async fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<bool, CronError>;
    async fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<bool, CronError>;
    async fn replace_and_set_enabled(&self, schedule: &NewSchedule, enabled: bool, created_at: Timestamp, flags: &[(ScheduleName, bool)]) -> Result<Option<Schedule>, CronError>;
}
impl AsyncScheduleStore for CronStorage { /* the methods exist as inherent async fns in 921ccdc */ }
```

`Scheduler::open` and `Scheduler::open_with_logger` take the store in place of a file path. `SqliteScheduleStore` is removed.

## Item 6b (run-c17v): sc-cron blocking store

**Record:** REQ-CRON-0020. **Lines:** about +930, estimate: the async store is 1,222; the row type (212) and the create statements (78) are shared, the rest is written again without `async`.

**Take:** nothing. `ScheduleStore` (the trait published in 0.4.0, `src/store.rs`, 68 lines) moves to `src/blocking/` unchanged, behind the feature `blocking`.

**New:**

```rust
pub struct BlockingCronStorage;
impl BlockingCronStorage {
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static;
}
impl ScheduleStore for BlockingCronStorage { /* every method of the published trait */ }
```

The scheduler's worker keeps its 0.4.0 path for `ScheduleStore` (store calls on tokio's blocking pool) under `blocking`.

## Item 7 (run-twly): write-rate proof

**Record:** NFR-DBSQ-0001. **Lines:** 0 production.

**Take:** `22a9129` (`examples/storage_probe.rs`, `examples/workload/mod.rs`), `fdb3192` (payload fix), from `wave/phase-g-w3r-sqlite57`. **Leave:** the transaction probe cases; the record asks for the write rate only.

## Item 8 (run-6yee): blocking traits and blocking SQLite

**Records:** REQ-STO-0005, REQ-DBSQ-0022 (REQ-STO-0007 retired at `d66ea3f`). **Lines:** about +230, estimate: `sc-storage` blocking folder about +90; SQLite blocking folder about +140 (storage and query about +60, the async twin measured 57; atomic about +80).

**Take:** nothing. `BlockingStorage<T>` exists on develop (`sc-storage/src/blocking/mod.rs`, 15 lines) with six methods; three move to the query trait.

**New** (`sc-storage/src/blocking/`):

```rust
pub trait BlockingStorage<T: StorageRow>: Send + Sync {
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn read_all(&self) -> Result<Vec<T>, StorageError>;
    fn write(&self, row: &T) -> Result<(), StorageError>;
}
pub trait BlockingStorageQuery<T: StorageRow>: BlockingStorage<T> {
    fn read_where(&self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
    fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
}
pub trait BlockingAtomicStorage: Send + Sync {
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
pub struct BlockingTransaction<'t> { /* read, write, read_where, count, delete: the twins of Transaction's methods */ }
```

**SQLite** (`sc-runtime-db-sqlite/src/blocking/`, feature `blocking`): `impl BlockingStorage<T>`, `BlockingStorageQuery<T>` and `BlockingAtomicStorage for SharedDb`, on the copy's own blocking calls: `Writer::submit` for a write or delete, `SharedDb::read_with_deadline` for a read, `SharedDb::with_transaction` for the atomic unit. The row operations (`WriteOp`, `ReadOp`, `filter_sql`) are shared with the async folder.

## Item 9 (run-y80p): generated apps

**Record:** REQ-RUN-0333 (layouts: REQ-RUN-0326). **Lines:** delta unknown; baseline counted. Template files are production lines: `sc-lint.toml` `[line_counts] paths` includes `template/**/*.rs`. What the template holds today (pyr, 5 Dec, on `d66ea3f`, non-blank non-comment lines before `#[cfg(test)]`, `tests/` excluded; an estimate because `sc-lint lint line-counts` failed to start, `ModuleNotFoundError: sc_lint`): all template Rust about 4,814; the storage, layout, open and cron files about 2,546, of which the three store crates are 798 (`store-sqlite` 223, `store-postgres` 255, `store-mysql` 320), `schema` 535, `store-adaptor` 238, `daemon/src/cron.rs` 184, layouts 567, opens 213. Item 9 replaces the store crates and their adaptor with the new storage, so its delta lies between about -1,000 (store crates and adaptor removed, call sites unchanged) and an increase; no figure is given until the template's new storage calls are written down as signatures.

**Take:** nothing identified.

**New in the scaffolding:**

```rust
/// The one place this application creates and updates its tables.
pub async fn manage_tables(db: &AppDatabase) -> Result<(), StorageError> {
    // 1. this application's create statements
    // 2. with the cron option: sc_cron::SQLITE_SCHEMA (or the engine's)
    // 3. update statements for later releases, in order
}
```

The README of the generated app names this function. The SQLite path names `sc-runtime-db-sqlite`; the server path names `sc-runtime-db-sqlx` by feature; the daemon passes its database to cron; generation rejects cron with no database; one round-trip test per row type.

## Not known

- Item 5: whether the async atomic unit can sit on the copy's `with_transaction`.
- Item 6b and item 8: nothing built; the figures are estimates.
- Item 9: no figure.
- Whether sc-cron's cooperative-shutdown tests can be kept as written once the SQLite hooks they drive are gone.
- The picks have not been tried: a cherry-pick onto develop may conflict, and the "adapt" lists are from reading, not from a build.
