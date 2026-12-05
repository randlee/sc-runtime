# phase-g waves 3-5: cut from the boundary map

pyr, 5 Dec 2026, hardening round 2 (scope, critical and ceremony findings on `def7f2f` applied). Wave 2 (items 1, 2, 4a) is in flight and not re-cut. This file is the only statement of the contract and of each bead; `plan-d1-d5.md` items 3 to 9 keep only their measured history and point here.

**Base:** wave 2's head. **Counter:** `sc-lint lint line-counts` prod. **Records:** `d66ea3f` plus the ADR-RUN-0023 amendment below. Every figure says *measured* (sc-lint on a named tree) or *estimate* (with its basis).

## Corrections this round

- **sc-cron uses more than `read_where`.** At `921ccdc` it calls `Transaction::count` (active-row cap, `storage/create.rs:102`), `Transaction::insert` (`create.rs:127`), `Transaction::read`, `read_where` and `TransactionMode::{ReadOnly, ReadWrite}` (`scan.rs`, `fence.rs`, `flags.rs`, `adapter.rs`). It never calls `delete`, and never calls `count` or `delete` on `StorageQuery`. The contract therefore takes `3494e17` as it is (with `insert`, `count`, `TransactionMode`); only `StorageQuery::count` and `delete` stay on hold (run-jt55, run-qi3a).
- **No trims to the copied transaction code.** Savepoints, `insert` and `TransactionMode` stay: cron uses the last two and the savepoints give a failed statement its clean abort. This follows Rand's rule: copy, and change only what is proven to improve.
- **The producer is already bounded.** `8c12261` races the producer against the read pool's request deadline (`async_impl/transaction.rs:283`, `deadline(spec.mode())`), which ends a stalled producer with `DBSQ.DEADLINE_EXCEEDED`. g-sqlite-async proves it with a test.
- **Cron end-to-end on SQLite lives in the generated app**, not in sc-cron: ADR-RUN-0023 and `boundaries/sc-cron` forbid a sc-cron edge to `sc-runtime-db-sqlite`.

## Prerequisite, before wave 3 dispatch (pyr, records branch, PR #277)

ADR-RUN-0023 amendment, written with judge-jev's req-author: the atomic unit (`AtomicStorage` and `BlockingAtomicStorage`, producer closure, rollback on error, deadline-bounded producer), the SQLite bridge thread on `SharedDb::with_transaction`, `AsyncStore` public with `Request` `#[non_exhaustive]`, and the bundled blocking cron store sharing one decision core with the async store. Raptor `issues: 0` and judge-jev pass, or the decision goes to Rand.

## Boundary map

| Boundary | Contract change | Edges |
|---|---|---|
| `sc-storage` | Async atomic unit as `3494e17`: `TransactionMode`, `TransactionSpec::new(name, mode)`, `RowDescription`, `TransactionFuture`, `TransactionDriver` (read, write, insert, read_where, count), `Transaction` (same five), `AtomicStorage`. Blocking twins: `BlockingStorage<T>` reduced to read/read_all/write, `BlockingStorageQuery<T>::read_where`, `BlockingTransactionDriver`, `BlockingTransaction`, `BlockingAtomicStorage`. `StorageError` derives `Clone`, so its source becomes `Arc` (`eec2d8d`). Features `async` (default), `blocking`, `conformance`. | no workspace edge (unchanged) |
| `sc-runtime-db-sqlite` | Typed errors (`DBSQ.OPEN`, `DBSQ.SQLITE`, `DBSQ.DEADLINE_EXCEEDED`); `AtomicStorage for SharedDb`; blocking traits for `SharedDb` in a new `blocking_impl/` (the copy's private `blocking/` keeps `SqliteWriterError`). | depends on `sc-storage` (wave 2) |
| `sc-cron` | `AsyncStore`, `Request` (`#[non_exhaustive]`), `Reply`, `Value` public; blanket `impl<S: ScheduleStore + 'static> AsyncStore for S` under `blocking`; `ScheduleStore` behind `blocking`; `CronRow`, `SQLITE_SCHEMA` only; `CronStorage`, `BlockingCronStorage`; `SqliteScheduleStore` and `rusqlite` removed; `Scheduler::open*` take a store. | gains `sc-storage`; loses `rusqlite` |
| `template` | Generated SQLite apps store through `SharedDb`; the daemon passes its database's storage to cron; one table management function runs `sc_cron::SQLITE_SCHEMA`. | consumer of all three |

## Wave table

Branch per wave: `wave/phase-g-wave<N>` from the previous wave's head, one commit per bead with its id (the runbook's convention; one shared worktree per wave). Ids are created when this plan passes the gate.

| Wave | Bead | closure_type | target_boundary | difficulty | must_follow (artifact) |
|---|---|---|---|---|---|
| 3 | **g-storage-contract** | contract | sc-storage | hard | wave 2 (`Storage<T>`, `StorageQuery<T>`) |
| 3 | **g-sqlite-errors** | boundary | sc-runtime-db-sqlite | normal | wave 2 (`SharedDb` on `Storage<T>`) |
| 3 | **g-write-rate** | boundary | sc-runtime-db-sqlite (examples) | normal | wave 2 (`Storage::write` on `SharedDb`) |
| 4 | **g-sqlite-async** | boundary (implementer) | sc-runtime-db-sqlite | hard | g-storage-contract (`TransactionDriver`, `AtomicStorage`); g-sqlite-errors (typed translation in `error.rs`) |
| 4 | **g-sqlite-blocking** | boundary (implementer) | sc-runtime-db-sqlite | normal | g-storage-contract (`BlockingTransactionDriver`, `BlockingAtomicStorage`); g-sqlite-errors (ungated error mapping, the empty `blocking_impl/mod.rs`) |
| 4 | **g-cron** | boundary (consumer) | sc-cron | hard | g-storage-contract (async and blocking traits, both conformance doubles) |
| 5 | **g-apps** | integration | template | hard | g-sqlite-async (`AtomicStorage for SharedDb`); g-sqlite-blocking (`BlockingAtomicStorage for SharedDb`); g-cron (`CronStorage`, `BlockingCronStorage`) |

**Critical path 3** (g-storage-contract, g-cron or g-sqlite-async, g-apps). **Width 3.** **Sprint count 7.** Owned paths are disjoint within each wave (listed per bead; checked by path below).

Every wave ends with quality-mgr and `hexide-bd-reviewer --aggressive` on the frozen head (the guideline allows no waiver; wave 5 changes template code).

**One-owner rules for shared files:** `crates/sc-runtime-db-sqlite/src/lib.rs`: g-sqlite-errors in wave 3 (adds `#[cfg(feature = "blocking")] mod blocking_impl;` and an empty `blocking_impl/mod.rs`), g-sqlite-async in wave 4. `crates/sc-cron/**`, `boundaries/sc-cron/**` and `Cargo.lock`: g-cron in wave 4. `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml`: g-storage-contract in wave 3. No bead creates a file inside another bead's paths in the same wave.

## g-storage-contract (wave 3)

**Requirements:** REQ-STO-0001, -0003, -0004, -0005, -0006, -0012. **ADRs:** ADR-RUN-0023 (as amended).

**Owned paths:** `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml`.

**Delete:** `read_where`, `count`, `delete` from develop's `BlockingStorage<T>` (`crates/sc-storage/src/blocking/mod.rs`; `read_where` moves to `BlockingStorageQuery<T>`).

**Sources:** `3494e17` as it is; `e65dde6` (`crates/sc-storage` hunks only); `eec2d8d` (`crates/sc-storage/src/error.rs` only: without it `3494e17`'s `#[derive(Clone)]` fails with E0277, measured on the trial). Trial on the wave-2 tree: picks clean, `cargo check --all-features` passes.

**Signatures** (`3494e17` unchanged for the async side; layer beads reference these):

```rust
// feature async: as 3494e17 crates/sc-storage/src/{transaction.rs, async_impl/transaction.rs}
pub enum TransactionMode { ReadOnly, ReadWrite }
#[non_exhaustive] pub struct TransactionSpec;
impl TransactionSpec { pub fn new(name: impl Into<String>, mode: TransactionMode) -> Self; pub fn name(&self) -> &str; pub const fn mode(&self) -> TransactionMode; }
pub struct RowDescription { pub table: &'static str, pub columns: &'static [&'static str], pub key_columns: &'static [&'static str] }
pub type TransactionFuture<'a, R> = Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>;
pub trait TransactionDriver: Send {
    fn transaction_aborted(&self, _error: &StorageError) -> bool { false }
    fn read<'a>(&'a mut self, row: RowDescription, key: &'a [StorageValue]) -> TransactionFuture<'a, Option<Vec<StorageValue>>>;
    fn write<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn insert<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn read_where<'a>(&'a mut self, row: RowDescription, filter: &'a Filter, order: &'a Order, limit: NonZeroU32) -> TransactionFuture<'a, Vec<Vec<StorageValue>>>;
    fn count<'a>(&'a mut self, row: RowDescription, filter: &'a Filter) -> TransactionFuture<'a, u64>;
}
pub struct Transaction<'t>;
impl<'t> Transaction<'t> {
    pub fn new(driver: &'t mut dyn TransactionDriver, mode: TransactionMode) -> Self;
    pub fn finish<R>(self, result: Result<R, StorageError>) -> Result<R, StorageError>;
    pub async fn read<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    pub async fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    pub async fn insert<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;   // fails on an existing key
    pub async fn read_where<T: StorageRow>(&mut self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
    pub async fn count<T: StorageRow>(&mut self, filter: &Filter) -> Result<u64, StorageError>;
}
pub trait AtomicStorage: Send + Sync { /* transaction(spec, producer) as 3494e17 */ }

// feature blocking (new; the twins of the async items, no future types)
pub trait BlockingStorage<T: StorageRow>: Send + Sync {
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn read_all(&self) -> Result<Vec<T>, StorageError>;
    fn write(&self, row: &T) -> Result<(), StorageError>;
}
pub trait BlockingStorageQuery<T: StorageRow>: BlockingStorage<T> {
    fn read_where(&self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
}
pub trait BlockingTransactionDriver {
    fn transaction_aborted(&self, _error: &StorageError) -> bool { false }
    fn read(&mut self, row: RowDescription, key: &[StorageValue]) -> Result<Option<Vec<StorageValue>>, StorageError>;
    fn write(&mut self, row: RowDescription, values: Vec<StorageValue>) -> Result<(), StorageError>;
    fn insert(&mut self, row: RowDescription, values: Vec<StorageValue>) -> Result<(), StorageError>;
    fn read_where(&mut self, row: RowDescription, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<Vec<StorageValue>>, StorageError>;
    fn count(&mut self, row: RowDescription, filter: &Filter) -> Result<u64, StorageError>;
}
pub struct BlockingTransaction<'t>;
impl<'t> BlockingTransaction<'t> {
    pub fn new(driver: &'t mut dyn BlockingTransactionDriver, mode: TransactionMode) -> Self;
    pub fn finish<R>(self, result: Result<R, StorageError>) -> Result<R, StorageError>;
    // read, write, insert, read_where, count: blocking twins of Transaction's methods
}
pub trait BlockingAtomicStorage: Send + Sync {
    /// Runs `producer` in one transaction: commits on Ok, rolls back on Err, and runs it again
    /// when the adapter reports a conflict (`transaction_aborted`), as the async unit does.
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
// error.rs (eec2d8d)
impl StorageError { pub fn with_shared_source(self, source: Arc<dyn Error + Send + Sync>) -> Self; }
```

**New test code:** the blocking conformance suite, the twin of `3494e17`'s async suite (352 lines measured), behind `conformance`; about 300 lines, estimate. Both suites go under `[line_counts.exclusions]` in `sc-lint.toml` with Rand's ruling 3 as the reason, by file path: `crates/sc-storage/src/conformance.rs`, `crates/sc-storage/src/async_impl/conformance.rs`, `crates/sc-storage/src/async_impl/conformance/**`, `crates/sc-storage/src/blocking/conformance.rs`, `crates/sc-storage/src/blocking/conformance/**`.

**Acceptance (boundary:sc-storage):** builds with default features, `--features blocking`, `--no-default-features --features blocking` and `--all-features`; sc-lint boundary validation clean; both conformance suites pass against an in-crate in-memory double (the async suite's existing double; its blocking twin); the blocking suite covers commit on Ok, rollback on Err, rerun on `transaction_aborted`, and `insert` failing on an existing key.

**Lines:** about +315: async contract +195 measured (trial: sc-storage 358 to 905 with 352 of conformance), error source +6 measured, blocking traits and transaction about +115, estimate (the async transaction file is 152 measured; the blocking twin has no future plumbing).

**Does not close:** any adapter or consumer of the traits.

## g-sqlite-errors (wave 3)

**Requirements:** REQ-STO-0004, REQ-DBSQ-0028. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/error.rs`, `error_codes.rs`, `error_catalog.rs`, `read_lane_error.rs`, `constants.rs`, `writer/**`, `blocking/**`, `async_impl/mod.rs`, `async_impl/tests.rs`, `test_rows.rs`, `lib.rs`, `blocking_impl/mod.rs` (created empty), `crates/sc-runtime-db-sqlite/tests/errors.rs`.

**Sources:** `2f3e118`, `49b09f4` (pick clean on the wave-2 tree and `cargo check --all-features` passes, measured); the non-transaction hunks of `fb0924c`, `f0cff44` and `96f8985` (`error.rs`, `writer/**`, `constants.rs`; their `transaction/`, `async_impl/transaction*` and `docs/` hunks go to g-sqlite-async or are dropped; `sc-runtime-db-sqlx` hunks dropped). **Adapt:** move the native-to-`StorageError` mapping (`native_error` and the classifier, today in the async-gated `transaction.rs`) into ungated `error.rs`, so the blocking implementation can use it.

**Acceptance (boundary:sc-runtime-db-sqlite):** every public fn returns `StorageError` (inspection, REQ-DBSQ-0028); `tests/errors.rs` asserts the kind, the code and `retryable()` for open failure, SQLite failure, unavailable, constraint violation and deadline (REQ-STO-0004); no code compares SQLite error text; crate tests and clippy `-D warnings` green, `CARGO_BUILD_JOBS=4`.

**Lines:** about +165: +64 measured for `2f3e118` and `49b09f4` (sqlite 3,064 to 3,128); the rest about +100, measured on the old base (`plan-d1-d5.md` item 3).

## g-write-rate (wave 3)

**Requirements:** NFR-DBSQ-0001. **ADRs:** ADR-RUN-0015.

**Owned paths:** `crates/sc-runtime-db-sqlite/examples/storage_probe.rs`, `crates/sc-runtime-db-sqlite/examples/workload/**` (examples are found without a `Cargo.toml` entry).

**Sources:** `22a9129`, `fdb3192`.

**Acceptance:** on the controlled host (`atmbench`, ADR-RUN-0015), in one campaign: median write rate at least 46,000 writes/s; at least atm-core's median; zero write errors. A failed run is a failed bead, reported, never rerun to green. The phase's DONE requires the same three numbers again on the final `integrate/phase-g` head (runbook), so later waves cannot slow the write path unseen.

**Lines:** 0 production (examples).

## g-sqlite-async (wave 4)

**Requirements:** REQ-STO-0003, -0012 (transaction `read_where`), REQ-DBSQ-0022 (async statements). **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/async_impl/transaction.rs`, `async_impl/transaction/**`, `transaction.rs`, `transaction/**`, `reply.rs`, `shared_db.rs`, `shared_db_reader_lanes.rs`, `lib.rs`, `tests/conformance.rs`.

**Sources, in order:** `8c12261`, `5eba89a`, `e65dde6` (sqlite hunks), then the `transaction/` and `async_impl/transaction*` hunks of `fb0924c` and `f0cff44`. Taken as copied; no trims. Trial: `8c12261` and `5eba89a` pick clean on the wave-2 tree with the contract.

**Acceptance (boundary:sc-runtime-db-sqlite):** the async conformance suite passes against `SharedDb`, including commit on Ok, rollback on Err, `insert` on an existing key failing, transaction `read_where` honouring filter, order and limit; a producer that never finishes ends with `DBSQ.DEADLINE_EXCEEDED` and a write submitted meanwhile from another task completes after it (driven by Tokio's paused clock, no sleeps). The conflict rerun is proven by the contract's double, not here: SQLite's `BEGIN IMMEDIATE` writer does not conflict. Crate tests and clippy green.

**Lines:** about +690, measured: the trial with items 1, 2, 5 and the two clean error commits counts sqlite 3,817; less 3,064 (wave 2) and 64 (g-sqlite-errors) leaves 689 for this bead's commits. The two conflicting hunks add about 30, estimate.

**Does not close:** cron on SQLite (g-apps).

## g-sqlite-blocking (wave 4)

**Requirements:** REQ-DBSQ-0022 (blocking statements), REQ-STO-0003, -0004, -0005 on the blocking path. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/blocking_impl/**`, `crates/sc-runtime-db-sqlite/tests/blocking_conformance.rs`.

**Sources:** none; written on the copy's blocking calls, all `pub(crate)` in the same crate and not edited: `Writer::submit` (`writer/mod.rs`), `SharedDb::read_with_deadline` and `SharedDb::with_transaction` (`shared_db.rs`), `WriteOp`, `ReadOp`, `filter_sql` (`writer/ops.rs`), the ungated mapping in `error.rs` (g-sqlite-errors).

**Acceptance (boundary:sc-runtime-db-sqlite):** the blocking conformance suite passes against `SharedDb` built with `--no-default-features --features blocking` (that build has no Tokio, so it proves REQ-DBSQ-0022's "no async runtime call"); crate tests and clippy green.

**Lines:** about +200, estimate: storage and query about +60 (the async twin measured 57); `BlockingTransactionDriver` over `with_transaction` about +140 (the async driver is 157 measured in `transaction.rs`, less the bridge and futures).

**Does not close:** blocking cron on SQLite (g-apps).

## g-cron (wave 4)

**Requirements:** REQ-CRON-0001, -0004, -0020, -0021, NFR-CRON-0001. **ADRs:** ADR-RUN-0023 (as amended), -0013, -0014, -0018.

**Owned paths:** `crates/sc-cron/**`, `boundaries/sc-cron/**`, `Cargo.lock`.

**Delete:** `src/sqlite.rs`, `src/sqlite_scope.rs`, `src/sqlite_schema.rs`, `src/worker/store_calls.rs`, `src/sqlite_cooperative_tests.rs`, `src/sqlite_cooperative_lifecycle_tests.rs`, `src/sqlite_cooperative_transaction_tests.rs`; `rusqlite` from `Cargo.toml`; `SqliteScheduleStore` from the facade. Each cooperative-shutdown case in the deleted test files (ADR-RUN-0018) is listed in the commit and either shown covered by an existing worker test or ported to the test double.

**Sources, in order:** `752438a`, `f84215e`, `8cb9421`, `921ccdc` (code; `schema.rs` keeps `SQLITE_SCHEMA` only; CI workflow hunks dropped).

**Adapt:**
- `src/storage/` becomes `src/async_impl/` behind `async`; `CronStorage::new` bound `StorageQuery<CronRow> + AtomicStorage`.
- **One decision core** (`src/store_core/`): admission (name uniqueness via `insert`, the active-row cap via `count`), generation fencing, filter and order construction, row-to-schedule mapping, moved out of `storage/` as plain functions over row values. `CronStorage` and `BlockingCronStorage` each supply only transaction plumbing.
- `BlockingCronStorage` (`src/blocking/cron_storage.rs`, behind `blocking`) implements `ScheduleStore` on `BlockingStorageQuery<CronRow> + BlockingAtomicStorage`.
- `AsyncStore`, `Request` (`#[non_exhaustive]`), `Reply`, `Value` exported; the reply type of each `Request` variant written on the variant; the blanket impl for `ScheduleStore` under `#[cfg(feature = "blocking")]`. The worker takes `Arc<dyn AsyncStore>`; a blocking store reaches it through the blanket impl, so the worker has one path.
- Test doubles: `tests/common/{memory,test_adapter}.rs` and `src/test_adapter.rs` adapted to the contract; integration targets that need `ScheduleStore` get `required-features = ["blocking"]`.

**Signatures:**

```rust
pub struct CronRow { /* one field per column of sc_cron_schedule, as 921ccdc storage/row.rs */ }
impl StorageRow for CronRow { /* table "sc_cron_schedule", key ["id"] */ }
pub const SQLITE_SCHEMA: &str;
pub trait AsyncStore: Send + Sync { fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply; }
#[non_exhaustive] pub enum Request { /* one variant per ScheduleStore operation, as 921ccdc */ }
pub struct CronStorage;
impl CronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: StorageQuery<CronRow> + AtomicStorage + Send + Sync + 'static; }
pub struct BlockingCronStorage;
impl BlockingCronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static; }
impl ScheduleStore for BlockingCronStorage { /* every 0.4.0 method */ }
```

**Acceptance (boundary:sc-cron):** one scenario table (create, duplicate name rejected, active-row cap, query limit and ascending id order and selection, fenced update with a stale generation, set_enabled, replace) runs against `CronStorage` on the async double and `BlockingCronStorage` on the blocking double with identical results; a third-party `AsyncStore` implementation in `tests/` compiles and is driven by the scheduler; sc-cron tests pass with default features, `--features blocking` and `--no-default-features --features blocking`; `cargo tree -p sc-cron -e normal --all-features` lists no database client (NFR-CRON-0001); clippy green.

**Lines:** about +350, estimate: `921ccdc`'s storage move measured +199 against develop's 9,627; the blocking store over the shared core about +150 (plumbing only, by analogy with the async `adapter.rs`); the 1,404 deleted SQLite lines are inside the +199.

**Does not close:** cron on a real database (g-apps).

## g-apps (wave 5)

**Requirements:** REQ-RUN-0333 (SQLite and cron statements), REQ-RUN-0326, REQ-CRON-0001, -0004, -0020, -0021, REQ-STO-0003. **ADRs:** ADR-RUN-0023, -0019.

**Owned paths:** `template/**` (the cargo-generate template, its `cargo-generate.toml` and `hooks/`, which hold the generator).

**Delete:** `template/crates/store-sqlite/**` (223 lines), the SQLite paths of `template/crates/store-adaptor/**`, the cron database open in `template/crates/daemon/src/cron.rs`.

**Acceptance (integration):** generated with each SQLite layout of REQ-RUN-0326, the app builds and its tests pass; it stores through `sc-runtime-db-sqlite`; the daemon with cron passes its application database's storage to `Scheduler::open`; generation rejects cron with the no-database layout; one table management function runs `sc_cron::SQLITE_SCHEMA` and the README names it; one round-trip test per row type; a generated cron test runs the scheduler over `SharedDb` through `CronStorage` and through `BlockingCronStorage` (create, cap, bounded query, fenced update, rollback on a failed producer); the app's `cargo tree` lists no `sqlx-sqlite` and one `libsqlite3-sys`.

**Lines:** 0 counted (sc-lint counts no template file, measured). Size for review: about -300 to +200 template lines, estimate (store-sqlite and its adaptor paths out; wiring and the cron test in).

**Does not close:** REQ-RUN-0333's server-engine statements (sqlx, D6).

## Not in waves 3-5

`StorageQuery::count` and `delete` (run-jt55, run-qi3a): wait for Rand; no D1-D5 code calls them. D6 (sqlx), D7 (removals including `060f0f8`).

## Total (counted production lines against develop)

Wave 2 +2,512 measured for items 1 and 2, plus 4a's split. Waves 3-5: 315 + 165 + 690 + 200 + 350 + 0, about +1,720 (about +1,000 of it measured). About **+4,230**, error about ±300.
