# phase-g waves 3-5: cut from the boundary map

pyr, 5 Dec 2026. Wave 2 (items 1, 2, 4a) is in flight and not re-cut. This file is the only statement of the contract and of each bead; `plan-d1-d5.md` keeps measured history only.

**Base:** wave 2's head. **Counter:** `sc-lint lint line-counts` prod. **Records:** `d66ea3f` plus ADR-RUN-0023 v0.2.0 (`2fad161`, judge-jev pass). Every figure says *measured* (sc-lint on a named tree) or *estimate* (with its basis).

## Gate before wave 3 dispatch

ADR-RUN-0023 v0.2.0 merged with PR #277. It records decisions 7-12: the atomic unit and its rerun on conflict; the transaction handle's `read`, `write`, `insert` (fails on an existing key), `read_where`, `count`; read-only and read-write modes; per-statement rollback (SQLite: one savepoint per statement); the SQLite bridge thread bounded by the read pool's request deadline; `AsyncStore`, `Request`, `Reply`, `Value` public with the blanket impl under `blocking`. Rand's hold (run-jt55, run-qi3a) covers `StorageQuery::count` and `delete` only.

## Boundary map

| Boundary | Contract change | Edges |
|---|---|---|
| `sc-storage` | Async atomic unit as `3494e17`; its blocking twins; blocking storage traits split as the async ones; `StorageError` source `Arc` (`eec2d8d`). Features `async` (default), `blocking`, `conformance`. | none (unchanged) |
| `sc-runtime-db-sqlite` | Typed errors; `AtomicStorage for SharedDb`; blocking traits for `SharedDb` in a new `blocking_impl/`. Tokio stays a non-optional dependency: the copied writer and reader pool use it internally. | `sc-storage` (wave 2) |
| `sc-cron` | Features `async` (default) and `blocking = ["async"]`; `AsyncStore` public; `ScheduleStore` behind `blocking`; `CronRow`, `SQLITE_SCHEMA`; `CronStorage`, `BlockingCronStorage`; `SqliteScheduleStore` and `rusqlite` removed. | gains `sc-storage`; loses `rusqlite` |
| `template` | Generated SQLite apps store through `SharedDb`; the daemon passes its database's storage to cron. | consumer of all three |

## Wave table

| Wave | Bead | closure_type | target_boundary | difficulty | must_follow (artifact) |
|---|---|---|---|---|---|
| 3 | **g-storage-contract** | contract | sc-storage | hard | wave 2 (`Storage<T>`, `StorageQuery<T>`) |
| 3 | **g-sqlite-errors** | boundary | sc-runtime-db-sqlite | normal | wave 2 (`SharedDb` on `Storage<T>`) |
| 4 | **g-sqlite-async** | boundary (implementer) | sc-runtime-db-sqlite | hard | g-storage-contract (`TransactionDriver`, `AtomicStorage`); g-sqlite-errors (`native_error`, `WriteOp::Insert`, `with_transaction(&mut Transaction)`) |
| 4 | **g-sqlite-blocking** | boundary (implementer) | sc-runtime-db-sqlite | normal | g-storage-contract (`BlockingTransactionDriver`, `BlockingAtomicStorage`); g-sqlite-errors (the same three artifacts and the empty `blocking_impl/mod.rs`) |
| 4 | **g-cron** | boundary (consumer) | sc-cron | hard | g-storage-contract (async and blocking traits, both conformance doubles) |
| 5 | **g-apps** | integration | template | hard | g-sqlite-async (`AtomicStorage for SharedDb`); g-sqlite-blocking (`BlockingAtomicStorage for SharedDb`); g-cron (`CronStorage`, `BlockingCronStorage`) |
| 5 | **g-write-rate** | integration (NFR) | sc-runtime-db-sqlite examples | normal | g-sqlite-errors (writer); g-sqlite-async and g-sqlite-blocking (the final write path) |

**Critical path 3. Width 3** (waves 3, 4, 5: 2, 3, 2). **Sprint count 7.**

Every wave ends with quality-mgr and `hexide-bd-reviewer --aggressive` on the frozen head.

**One owner per file per wave.** Wave 3: `crates/sc-runtime-db-sqlite/**` (except `examples/`), `boundaries/sc-runtime-db-sqlite/**` and `Cargo.lock` to g-sqlite-errors; `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml` to g-storage-contract. Wave 4: per bead below; `Cargo.lock` to g-cron (the SQLite wave-4 picks add dev-dependency features only; `5eba89a` records the lock unchanged). g-sqlite-errors creates `blocking_impl/mod.rs` empty with its `mod` line so that the two wave-4 SQLite beads never share `lib.rs`.

## g-storage-contract (wave 3)

**Requirements:** REQ-STO-0001, -0003, -0004, -0005, -0006, -0012. **ADRs:** ADR-RUN-0023 decisions 7-10.

**Owned paths:** `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml`.

**Delete:** `read_where`, `count`, `delete` from develop's `BlockingStorage<T>` (`read_where` moves to `BlockingStorageQuery<T>`).

**Sources:** `3494e17` as it is; `e65dde6`; `eec2d8d` (`error.rs` only: without it `3494e17`'s `#[derive(Clone)]` on `StorageError` fails E0277, measured). Trial on the wave-2 tree: picks clean, `cargo check --all-features` passes.

**Signatures:**

```rust
// feature async: 3494e17 crates/sc-storage/src/{transaction.rs, async_impl/transaction.rs}, unchanged
pub enum TransactionMode { ReadOnly, ReadWrite }                              // ADR-RUN-0023 d9
#[non_exhaustive] pub struct TransactionSpec;
impl TransactionSpec { pub fn new(name: impl Into<String>, mode: TransactionMode) -> Self; pub fn name(&self) -> &str; pub const fn mode(&self) -> TransactionMode; }
pub struct RowDescription { pub table: &'static str, pub columns: &'static [&'static str], pub key_columns: &'static [&'static str] }
pub type TransactionFuture<'a, R> = Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>;
pub trait TransactionDriver: Send {
    fn transaction_aborted(&self, _error: &StorageError) -> bool { false }   // d7: conflict, run again
    fn read<'a>(&'a mut self, row: RowDescription, key: &'a [StorageValue]) -> TransactionFuture<'a, Option<Vec<StorageValue>>>;
    fn write<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn insert<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn read_where<'a>(&'a mut self, row: RowDescription, filter: &'a Filter, order: &'a Order, limit: NonZeroU32) -> TransactionFuture<'a, Vec<Vec<StorageValue>>>;
    fn count<'a>(&'a mut self, row: RowDescription, filter: &'a Filter) -> TransactionFuture<'a, u64>;
}
pub struct Transaction<'t>;  // new(driver, mode), finish(result); read, write, insert, read_where, count (d8)
pub trait AtomicStorage: Send + Sync { /* transaction(spec, producer), as 3494e17 */ }

// feature blocking (new): the same items without futures
pub trait BlockingStorage<T: StorageRow>: Send + Sync { /* read, read_all, write */ }
pub trait BlockingStorageQuery<T: StorageRow>: BlockingStorage<T> {
    fn read_where(&self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
}
pub trait BlockingTransactionDriver { /* transaction_aborted and the five operations, returning Result directly */ }
pub struct BlockingTransaction<'t>;  // new(&'t mut dyn BlockingTransactionDriver, mode), finish; the five operations
pub trait BlockingAtomicStorage: Send + Sync {
    /// Commits on Ok, rolls back on Err, runs `producer` again when the driver reports a conflict.
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
impl StorageError { pub fn with_shared_source(self, source: Arc<dyn Error + Send + Sync>) -> Self; }  // eec2d8d
```

**New test code:** the blocking conformance suite, twin of `3494e17`'s async suite (352 measured), about 300, estimate. Both suites go under `[line_counts.exclusions]` in `sc-lint.toml` (Rand's ruling 3): `crates/sc-storage/src/conformance.rs`, `crates/sc-storage/src/async_impl/conformance.rs`, `crates/sc-storage/src/async_impl/conformance/**`, `crates/sc-storage/src/blocking/conformance.rs`, `crates/sc-storage/src/blocking/conformance/**`.

**Acceptance (boundary:sc-storage):** builds with default features, `--features blocking`, `--no-default-features --features blocking`, `--all-features`; sc-lint boundary validation clean; both suites pass against in-crate in-memory doubles and cover commit on Ok, rollback on Err, rerun on `transaction_aborted` (the double reports one conflict, then succeeds), a write rejected in read-only mode, `insert` failing on an existing key.

**Lines:** about +315: async +195 measured (trial sc-storage 358 to 905, of which 352 conformance), error +6 measured, blocking about +115, estimate (the async transaction file is 152 measured; the twin has no future plumbing).

## g-sqlite-errors (wave 3)

**Requirements:** REQ-STO-0004, REQ-DBSQ-0028. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/**` except `examples/**`; `boundaries/sc-runtime-db-sqlite/**`; `Cargo.lock`.

**Sources:** `2f3e118`, `49b09f4` (pick clean on the wave-2 tree, `cargo check --all-features` passes, measured). From `8c12261`, only its `writer/ops.rs` (`WriteOp::Insert`, `fn insert`), `writer/mod.rs` and `shared_db.rs` (`with_transaction` takes `&mut Transaction`, 6 lines) hunks. The `error.rs`, `writer/**`, `constants.rs`, `async_impl/mod.rs` and `async_impl/tests.rs` hunks of `fb0924c` and `f0cff44`; their `transaction/bridge.rs`, `tests/conformance.rs` and `docs/` hunks go to g-sqlite-async. **First task:** apply this hunk split on the wave-2 tree and record its measured lines in the bead; above +250 it comes back to pyr.

**Restore rule (wave 2 ruling, 5 Dec):** wave 2 deletes every copied item with no caller (clippy `dead_code` at `8fe1c94`, listed in `run-2ma1-clippy-8fe1c94.txt`). A wave-3 or wave-4 bead that calls one restores it from `b98c850` as copied, inside its own owned paths, in the commit that adds the caller. Expected: writer `submit`, `Sync`, `SUBMIT_RETRY_INTERVAL`, `blocking/error.rs` variants and `with_transaction` support (g-sqlite-errors or g-sqlite-blocking); `WriteOp`/`ReadOp` `Count` and `count` (g-sqlite-errors, for transaction `count`). `Delete` and the reader metrics stay deleted.

**Observer errors:** the observer `emit` returns the unexported `AtmError` at `8fe1c94`; it returns `StorageError` after this bead, so an observer can be implemented outside the crate.

**New code:** `pub(crate) fn native_error(error: SqliteWriterError) -> StorageError` in ungated `error.rs`, classifying by `SqliteWriterError` variant and rusqlite's error code, never by message text. g-sqlite-async's pick of `8c12261` drops its own copy and calls this one.

**Cargo.toml:** feature `blocking = ["sc-storage/blocking"]`.

**Acceptance (boundary:sc-runtime-db-sqlite):** every public fn returns `StorageError` (REQ-DBSQ-0028); `tests/errors.rs` asserts kind, code and `retryable()` for open failure, SQLite failure, unavailable, constraint violation and deadline (REQ-STO-0004); `WriteOp::Insert` on an existing key returns the constraint error; a test observer outside the crate implements `emit` returning `StorageError`; clippy `-D warnings` shows no `dead_code`; sc-lint boundary validation clean; crate tests and clippy `-D warnings` green, `CARGO_BUILD_JOBS=4`.

**Lines:** about +265: +64 measured (`2f3e118`, `49b09f4`); `8c12261`'s ops hunk +94 (its diffstat); the rest about +100, measured on the old base (item 3). The first task remeasures.

## g-sqlite-async (wave 4)

**Requirements:** REQ-STO-0003, -0012 (transaction `read_where`), REQ-DBSQ-0022 (async statements). **ADRs:** ADR-RUN-0023 decisions 7-11.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/{async_impl/**, transaction.rs, transaction/**, reply.rs, shared_db_reader_lanes.rs, lib.rs}`, `crates/sc-runtime-db-sqlite/{Cargo.toml, README.md, tests/conformance.rs}`, `boundaries/sc-runtime-db-sqlite/**`.

**Sources:** the remaining hunks of `8c12261`; `5eba89a`; the `transaction/` and `tests/` hunks of `fb0924c` and `f0cff44`. Taken as copied.

**Producer bound:** the read pool's `request_deadline` (default 10 s, `SharedReadPoolConfig`), at `8c12261` `src/async_impl/transaction.rs:283` (`race(run, expiry, deadline(spec.mode()))`, read on that commit). A read-write producer past it ends with `Timeout`, code `DBSQ.DEADLINE_EXCEEDED`, and its transaction rolls back.

**Acceptance (boundary:sc-runtime-db-sqlite):** the async conformance suite passes against `SharedDb` (commit, rollback on Err, read-only rejection, `insert` on an existing key, transaction `read_where` filter, order and limit). Deadline test: `request_deadline` 1 s, Tokio clock paused; the producer awaits a channel that is never sent; the test advances the clock past the deadline explicitly, asserts `DBSQ.DEADLINE_EXCEEDED`, then submits a write and asserts it commits. Each step waits on the previous one's result, so no ordering between threads is assumed. sc-lint boundary validation clean; crate tests and clippy green. Conflict rerun is proven by the contract's double: SQLite's `BEGIN IMMEDIATE` writer does not conflict.

**Lines:** about +625: the trial with items 1, 2, 5 and the two clean error commits counts sqlite 3,817, measured; less 3,064 (wave 2), 64 and 94 (g-sqlite-errors) leaves 595; conflicting hunks about +30, estimate.

**Does not close:** cron on SQLite (g-apps).

## g-sqlite-blocking (wave 4)

**Requirements:** REQ-DBSQ-0022 (blocking statements), REQ-STO-0003, -0004, -0005 on the blocking path. **ADRs:** ADR-RUN-0023 decisions 7-10.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/blocking_impl/**`, `crates/sc-runtime-db-sqlite/tests/blocking_conformance.rs`.

**Uses, not edited** (`pub(crate)`, all present after wave 3): `Writer::submit`, `SharedDb::read_with_deadline`, `SharedDb::with_transaction`, `WriteOp`, `ReadOp`, `filter_sql`, `native_error`.

**Acceptance (boundary:sc-runtime-db-sqlite):** the blocking conformance suite passes against `SharedDb` with `--features blocking`, called from plain `#[test]` functions with no runtime entered (REQ-DBSQ-0022: the caller needs no async runtime); `rg 'tokio|block_on|Handle::' src/blocking_impl` is empty; the suite covers commit, rollback on Err, read-only rejection, `insert` on an existing key, typed errors; crate tests and clippy green.

**Lines:** about +200, estimate: storage and query about +60 (the async twin is 57 measured); the transaction driver over `with_transaction` about +140 (`8c12261`'s `transaction.rs` is 156, less its futures).

**Does not close:** blocking cron on SQLite (g-apps).

## g-cron (wave 4)

**Requirements:** REQ-CRON-0001, -0004, -0020, -0021, NFR-CRON-0001. **ADRs:** ADR-RUN-0023 decision 12, -0013, -0014, -0018.

**Owned paths:** `crates/sc-cron/**`, `boundaries/sc-cron/**`, `Cargo.lock`.

**Sources, in order:** `752438a`, `f84215e`, `8cb9421`, `921ccdc` (code; `schema.rs` keeps `SQLITE_SCHEMA` only; CI workflow hunks dropped).

**Features:** `default = ["async"]`, `async = []`, `blocking = ["async"]` (the scheduler is async, so a blocking store reaches it through `AsyncStore`). Scheduler and worker under `async`.

**Public surface:**

```rust
pub trait AsyncStore: Send + Sync {                          // 921ccdc async_store.rs:22, unchanged
    fn cooperative(&self) -> bool;                           // required
    fn limits(&self) -> ScheduleLimits;                      // required
    fn attach_logger(&self, _logger: SharedCanonicalLog) {}  // defaulted
    fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply;  // required
}
pub mod store { pub use crate::async_store::{Request, Reply, Value}; }  // each Request variant documents its reply type
#[cfg(feature = "blocking")] impl<S: ScheduleStore + 'static> AsyncStore for S { /* 921ccdc */ }
pub struct CronRow;  impl StorageRow for CronRow { /* table "sc_cron_schedule", key ["id"] */ }
pub const SQLITE_SCHEMA: &str;
impl CronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: StorageQuery<CronRow> + AtomicStorage + Send + Sync + 'static; }
#[cfg(feature = "blocking")]
impl BlockingCronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static; }
```

**Shared core** (`src/store_core/`): decisions only, as plain functions: name conflict given the found row; cap check given the active count; next id given the highest row; generation fence check; filter and order builders; row-to-schedule mapping. **Duplicated in each store, by design:** the operation sequences (create: read by name, count active, read highest id, insert; fenced update; set enabled; scan; read), about 20 transaction calls. **Commits:** `store_core/` with `async_impl/` first; `blocking/` with the deletions second.

**Delete:** `src/sqlite.rs`, `src/sqlite_scope.rs`, `src/sqlite_schema.rs`, `src/worker/store_calls.rs`, the three `src/sqlite_cooperative_*tests.rs` files; `rusqlite`. Each cooperative-shutdown case (ADR-RUN-0018) is listed in the commit and shown covered by a worker test or ported to the double.

**Manifest `boundaries/sc-cron/sc-cron.toml`:** facade add `AsyncStore`, `store`, `CronRow`, `SQLITE_SCHEMA`, `CronStorage`, `BlockingCronStorage`, remove `SqliteScheduleStore`; `allowed_dependencies` add `sc-storage`, remove `rusqlite`; `allowed_test_double_paths` add `crates/sc-cron/tests/common/**` and `crates/sc-cron/src/test_adapter.rs`.

**Tests:** `tests/common/{memory,test_adapter}.rs` and `src/test_adapter.rs` adapted; targets that need `ScheduleStore` get `required-features = ["blocking"]`; new `tests/store_parity.rs` and `tests/third_party_store.rs`.

**Acceptance (boundary:sc-cron):** `tests/store_parity.rs` runs one scenario table (create, duplicate name rejected, active-row cap, query limit with ascending id and selection, fenced update with a stale generation, set_enabled, replace) against `CronStorage` and `BlockingCronStorage` on the contract's doubles with identical results; `tests/third_party_store.rs` implements `AsyncStore` outside the crate and the scheduler drives it; tests pass with default features and with `--features blocking`; `cargo tree -p sc-cron -e normal --all-features` lists no database client (NFR-CRON-0001); sc-lint boundary validation clean; clippy green.

**Lines:** about +500, estimate: `921ccdc`'s move +199 measured (net of the 1,404 deleted SQLite lines; includes `async_store.rs`, 227 measured); the blocking sequences about +300 (a third of the 921 measured lines of `storage/` adapter, create, fence, flags and scan at `921ccdc`). Above +650 it comes back to pyr.

**Does not close:** cron on a real database (g-apps).

## g-apps (wave 5)

**Requirements:** REQ-RUN-0333 (SQLite and cron statements), REQ-RUN-0326, REQ-CRON-0001, -0004, -0020, -0021, REQ-STO-0003. **ADRs:** ADR-RUN-0023, -0019.

**Owned paths:** `template/**` (cargo-generate template, `cargo-generate.toml`, `hooks/`).

**Delete:** `template/crates/store-sqlite/**` (223 lines), the SQLite paths of `template/crates/store-adaptor/**`, the cron database open in `template/crates/daemon/src/cron.rs`.

**Acceptance (integration):** for each SQLite layout of REQ-RUN-0326 the generated app builds and its tests pass; it stores through `sc-runtime-db-sqlite`; the daemon passes its database's storage to `Scheduler::open`; generation rejects cron with the no-database layout; one table function runs `sc_cron::SQLITE_SCHEMA` and the README names it; one round-trip test per row type; a generated cron test runs the scheduler over `SharedDb` through `CronStorage` and through `BlockingCronStorage` (create, cap, bounded query, fenced update, rollback on a failed producer); `cargo tree` lists no `sqlx-sqlite` and one `libsqlite3-sys`.

**Lines:** 0 counted (sc-lint counts no template file, measured). Template size about -220 to +200, estimate: -223 measured for `store-sqlite`, up to +200 for wiring and the cron test.

## g-write-rate (wave 5)

**Requirements:** NFR-DBSQ-0001. **ADRs:** ADR-RUN-0015.

**Owned paths:** `crates/sc-runtime-db-sqlite/examples/storage_probe.rs`, `crates/sc-runtime-db-sqlite/examples/workload/**`.

**Sources:** `22a9129`, `fdb3192` (their `Cargo.lock` hunk is not taken; the examples need no new dependency).

**Acceptance:** on `atmbench` (ADR-RUN-0015), on the wave-4 head and again on the final `integrate/phase-g` head: median at least 46,000 writes/s; at least atm-core's median; zero write errors. A failed run keeps the phase open and is never rerun to green.

**Lines:** 0 production (examples).

## Not in waves 3-5

`StorageQuery::count` and `delete` (run-jt55, run-qi3a), waiting for Rand. D6 (sqlx), D7 (removals including `060f0f8`).

## Total (counted production lines against develop)

Wave 2 +2,512 measured plus 4a's split. Waves 3-5: 315 + 265 + 625 + 200 + 500 = about +1,905, of which 1,153 measured (195 + 6 + 64 + 94 + 595 + 199). About **+4,420**, error about ±300.
