# phase-g waves 3-5: cut from the boundary map

pyr, 5 Dec 2026. Replaces the wave 3-5 rows of `~/.config/atm/share/run/phase-g-wave-plan.md`, which were cut from the item list and failed `hexide-sprint-plan-guidelines.md` (same-file beads, thin beads, mixed contract and implementation). Wave 2 (items 1, 2, 4a) is in flight and is not re-cut. Item detail (cherry-pick commits, measured lines, trial results) stays in `plan-d1-d5.md`; this file is the cut.

**Base:** wave 2's head. **Counter:** `sc-lint lint line-counts` prod. **Records:** `d66ea3f`. **ADR:** ADR-RUN-0023 for every bead; ADR-RUN-0013, -0018 for sc-cron beads.

## Boundary map

| Boundary (manifest) | Contract change | Edges (from the manifests) |
|---|---|---|
| `sc-storage` (`boundaries/sc-storage`) | Add `AtomicStorage`, `Transaction`, `TransactionDriver`, `TransactionSpec`, `TransactionFuture`, `RowDescription` (async); `BlockingStorage<T>` reduced to read/read_all/write, `BlockingStorageQuery<T>`, `BlockingAtomicStorage`, `BlockingTransaction` (blocking); `StorageError` source becomes `Arc` with `with_shared_source`; features `async` (default), `blocking`, `conformance`. Facade gains those names. | depends on nothing; forbidden edges to every workspace crate unchanged |
| `sc-runtime-db-sqlite` | Implements the async and blocking traits on `SharedDb` (REQ-DBSQ-0022). Error codes `DBSQ.OPEN`, `DBSQ.SQLITE`, `DBSQ.DEADLINE_EXCEEDED`. Facade: `SharedDb`, `SharedReadPoolConfig`, `SqliteObservability*` (wave 2). Features `async`, `blocking`. | `allowed_dependencies` gains `sc-storage` (wave 2 adds it with `07cdd62`) |
| `sc-cron` | `AsyncStore` public (Rand's ruling: as it is at `921ccdc`, 0 lines); `ScheduleStore` moves to `blocking/` unchanged; `CronRow: StorageRow`; `SQLITE_SCHEMA` only (REQ-CRON-0004); `CronStorage` (async, on `StorageQuery<CronRow> + AtomicStorage`); `BlockingCronStorage` (on `BlockingStorageQuery<CronRow> + BlockingAtomicStorage`); `SqliteScheduleStore` removed; `Scheduler::open*` take a store. Features `async`, `blocking`. | gains `sc-storage`; NFR-CRON-0001: no database client in the normal tree; dev-dependency on `sc-runtime-db-sqlite` for the integration test only |
| `template` (generated apps) | Store crates replaced by the new storage; one table management function runs `sc_cron::SQLITE_SCHEMA` (REQ-RUN-0333) | consumer of all three |

The atomic unit and the blocking traits change the same `sc-storage` files, so they are one contract bead. `sc-cron`'s contract (row, schema text, trait moves, features) is part of the same bead so no layer bead edits a registry file (`lib.rs`, `Cargo.toml`, manifests).

## Wave table

| Wave | Bead | closure_type | target_boundary | difficulty | must_follow |
|---|---|---|---|---|---|
| 3 | **g-contract** storage and cron contracts | contract | sc-storage, sc-cron (`vertical_rationale`: the contract sprint owns every interface the phase changes) | hard | wave 2 |
| 4 | **g-sqlite-async** atomic unit and typed errors on SQLite | boundary (implementer) | sc-runtime-db-sqlite | hard | g-contract (`AtomicStorage`, `TransactionDriver`) |
| 4 | **g-sqlite-blocking** blocking traits on SQLite | boundary (implementer) | sc-runtime-db-sqlite | normal | g-contract (`BlockingAtomicStorage`, `BlockingStorageQuery`) |
| 4 | **g-cron-async** sc-cron on the async storage traits | boundary (consumer) | sc-cron | hard | g-contract (`AsyncStore`, `CronRow`, test double) |
| 4 | **g-cron-blocking** bundled blocking cron store | boundary (consumer) | sc-cron | normal | g-contract (`ScheduleStore`, `BlockingStorageQuery`, blocking test double) |
| 5 | **g-write-rate** D5 proof against atm-core | integration | sc-runtime-db-sqlite | normal | g-sqlite-async (`SharedDb` write path) |
| 5 | **g-apps** generated apps and cron on real SQLite | integration | template, sc-cron tests | hard | g-sqlite-async, g-cron-async (`CronStorage` on `SharedDb`) |

**Critical path 3** (g-contract, g-sqlite-async, g-apps). **Width 4** (wave 4). **Sprint count 7.** Every wave 4 bead depends only on g-contract and has disjoint `owned_paths`.

Each wave ends with quality-mgr and a `hexide-bd-reviewer --aggressive` review on the frozen head; wave 5 included (the guideline allows no waiver).

## g-contract (wave 3)

**Requirements:** REQ-STO-0001, -0002, -0003, -0004, -0005, -0006, -0012 (read_where only), REQ-CRON-0004, -0020, NFR-CRON-0001. **ADRs:** ADR-RUN-0023, -0013.

**Owned paths:** `crates/sc-storage/**`, `boundaries/sc-storage/**`, `boundaries/sc-runtime-db-sqlite/**`, `boundaries/sc-cron/**`, `crates/sc-runtime-db-sqlite/Cargo.toml`, `crates/sc-runtime-db-sqlite/src/lib.rs`, `crates/sc-cron/Cargo.toml`, `crates/sc-cron/src/lib.rs`, `crates/sc-cron/src/row.rs`, `crates/sc-cron/src/schema.rs`, `crates/sc-cron/src/async_store.rs`, `crates/sc-cron/src/blocking/mod.rs`, `crates/sc-cron/src/blocking/store.rs`, `crates/sc-cron/tests/common/**`, `sc-lint.toml`, `Cargo.lock`.

**Delete:** `crates/sc-cron/src/store.rs` (moves to `blocking/store.rs` unchanged).

**Sources:** `3494e17` (async contract), `e65dde6` (sc-storage hunk only), `eec2d8d` (`crates/sc-storage/src/error.rs` only); `752438a` and `921ccdc` for `row.rs`, `schema.rs`, `async_store.rs`, `tests/common/{memory,test_adapter}.rs`. **Adapt:** drop `Transaction::insert`, `TransactionDriver::insert`, `TransactionMode`; `Transaction` and `TransactionDriver` carry `read`, `write`, `read_where` only (count/delete wait on Rand, run-jt55/run-qi3a); `schema.rs` keeps `SQLITE_SCHEMA` only; `AsyncStore` made `pub` as it is, including `impl<S: ScheduleStore + 'static> AsyncStore for S`; write the blocking traits and the blocking test double (new, about 60 lines, test code).

**Signatures** (the contract; layer beads reference, never restate):

```rust
// sc-storage, feature async
#[non_exhaustive] pub struct TransactionSpec;
impl TransactionSpec { pub fn new(name: impl Into<String>) -> Self; pub fn name(&self) -> &str; }
pub type TransactionFuture<'a, R> = Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>;
pub struct RowDescription { pub table: &'static str, pub columns: &'static [&'static str], pub key_columns: &'static [&'static str] }
pub trait AtomicStorage: Send + Sync {
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> impl Future<Output = Result<R, StorageError>> + Send
    where R: Send, F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send;
}
pub struct Transaction<'t>;
impl Transaction<'_> {
    pub async fn read<T: StorageRow>(&mut self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    pub async fn write<T: StorageRow>(&mut self, row: &T) -> Result<(), StorageError>;
    pub async fn read_where<T: StorageRow>(&mut self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
}
pub trait TransactionDriver: Send {
    fn read<'a>(&'a mut self, row: RowDescription, key: &'a [StorageValue]) -> TransactionFuture<'a, Option<Vec<StorageValue>>>;
    fn write<'a>(&'a mut self, row: RowDescription, values: Vec<StorageValue>) -> TransactionFuture<'a, ()>;
    fn read_where<'a>(&'a mut self, row: RowDescription, filter: &'a Filter, order: &'a Order, limit: NonZeroU32) -> TransactionFuture<'a, Vec<Vec<StorageValue>>>;
}
// sc-storage, feature blocking
pub trait BlockingStorage<T: StorageRow>: Send + Sync {
    fn read(&self, key: &[StorageValue]) -> Result<Option<T>, StorageError>;
    fn read_all(&self) -> Result<Vec<T>, StorageError>;
    fn write(&self, row: &T) -> Result<(), StorageError>;
}
pub trait BlockingStorageQuery<T: StorageRow>: BlockingStorage<T> {
    fn read_where(&self, filter: &Filter, order: &Order, limit: NonZeroU32) -> Result<Vec<T>, StorageError>;
}
pub trait BlockingAtomicStorage: Send + Sync {
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
pub struct BlockingTransaction<'t>; // read, write, read_where: blocking twins of Transaction's methods
// sc-storage error.rs
impl StorageError { pub fn with_shared_source(self, source: Arc<dyn Error + Send + Sync>) -> Self; }
// sc-cron
pub struct CronRow { /* one field per column of sc_cron_schedule, as 921ccdc */ }
impl StorageRow for CronRow { /* table "sc_cron_schedule", key ["id"] */ }
pub const SQLITE_SCHEMA: &str;
pub trait AsyncStore: Send + Sync { /* as 921ccdc src/async_store.rs, made pub */ }
pub trait ScheduleStore { /* 0.4.0, unchanged, feature blocking */ }
```

**Acceptance (boundary-rooted):** workspace builds with default features, with `--features blocking` and with `--no-default-features`; `sc-lint` boundary validation clean; the async and blocking conformance suites compile; `cargo tree -p sc-storage` lists no `rusqlite`, `sqlx-core` or workspace crate (REQ-STO-0006); `cargo tree -p sc-cron -e normal` lists no database client (NFR-CRON-0001); the sc-cron test doubles implement `StorageQuery<CronRow> + AtomicStorage` and `BlockingStorageQuery<CronRow> + BlockingAtomicStorage`; conformance files listed under `[line_counts.exclusions]` with Rand's ruling 3 as the reason.

**Lines:** about +515, estimate: sc-storage about +275 (async contract 185 measured on the trial, less about 40 for insert and modes, plus blocking traits about 90, plus the error source change about 40); sc-cron about +240 (`row.rs` 212 and `schema.rs` 78 measured at `921ccdc`, less the two server schema texts, about 50). Conformance suites (352 measured) are test code.

**Does not close:** any implementation of the traits (g-sqlite-async, g-sqlite-blocking, g-cron-async, g-cron-blocking).

## g-sqlite-async (wave 4)

**Requirements:** REQ-STO-0003, -0004, REQ-DBSQ-0022 (async statements), -0028. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/async_impl/**`, `crates/sc-runtime-db-sqlite/src/transaction.rs`, `crates/sc-runtime-db-sqlite/src/transaction/**`, `crates/sc-runtime-db-sqlite/src/reply.rs`, `crates/sc-runtime-db-sqlite/src/error.rs`, `crates/sc-runtime-db-sqlite/src/error_codes.rs`, `crates/sc-runtime-db-sqlite/src/error_catalog.rs`, `crates/sc-runtime-db-sqlite/src/read_lane_error.rs`, `crates/sc-runtime-db-sqlite/src/writer/**`, `crates/sc-runtime-db-sqlite/src/constants.rs`, `crates/sc-runtime-db-sqlite/tests/conformance.rs`.

**Sources, in order:** `8c12261`, `5eba89a`, `e65dde6` (sqlite hunks), `2f3e118`, `49b09f4`, `fb0924c`, `f0cff44` (code hunks only, not `docs/`), `96f8985` (sqlite hunks only). Trial on the wave-2 tree: `8c12261`, `5eba89a`, `2f3e118`, `49b09f4` pick clean and `cargo check --all-features` passes with the contract; `fb0924c` and `f0cff44` conflict in `error.rs`, `writer/mod.rs`, `transaction/bridge.rs`.

**Design decision (made):** the bridge at `8c12261` already sits on `SharedDb::with_transaction` (one bridge thread, `blocking_recv`, `with_transaction(|tx| serve(tx, begin))`). Keep it. **Delete after the pick:** `read_only` in `transaction.rs`, `insert` paths, the `STO.INCOMPLETE_OPERATION` rule, per-statement savepoints (do not pick `f7b53c9`).

**Acceptance:** the async conformance suite passes against `SharedDb` (REQ-STO-0003: success commits all, failure commits none, conflict reruns the producer; REQ-STO-0004: kind and `retryable()` asserted); no public fn returns a non-`StorageError` error and no code compares SQLite error text (REQ-DBSQ-0028, by inspection); crate tests and clippy `-D warnings` green with `CARGO_BUILD_JOBS=4`.

**Lines:** about +620, estimate: measured on the trial before trims +753 (transaction 304, bridge 84, transaction.rs 157, reply 44, error changes); trims about -130; the three conflicting error commits about +100 (measured on the old base).

**Does not close:** the write-rate proof (g-write-rate); cron on SQLite (g-apps).

## g-sqlite-blocking (wave 4)

**Requirements:** REQ-DBSQ-0022 (blocking statements, including "no async runtime call"), REQ-STO-0005. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/src/blocking/**`, `crates/sc-runtime-db-sqlite/tests/blocking_conformance.rs`.

**Sources:** none to pick; written on the copy's blocking calls: `Writer::submit` (write), `SharedDb::read_with_deadline` (read), `SharedDb::with_transaction` (atomic). Row operations (`WriteOp`, `ReadOp`, `filter_sql`) are used from `writer/`, not edited.

**Acceptance:** the blocking conformance suite passes against `SharedDb` with `--no-default-features --features blocking`; `rg -n "tokio|block_on|Handle::" crates/sc-runtime-db-sqlite/src/blocking` prints nothing; crate tests and clippy green.

**Lines:** about +140, estimate (storage and query about +60, the async twin measured 57; atomic about +80).

## g-cron-async (wave 4)

**Requirements:** REQ-CRON-0001, -0020 (async statements), -0021, NFR-CRON-0001. **ADRs:** ADR-RUN-0023, -0013, -0018.

**Owned paths:** `crates/sc-cron/src/async_impl/**` (the `storage/` of `752438a`, moved), `crates/sc-cron/src/scheduler.rs`, `crates/sc-cron/src/scheduler/**`, `crates/sc-cron/src/worker.rs`, `crates/sc-cron/src/worker/**`, `crates/sc-cron/tests/*.rs` except `tests/common/**` and `tests/sqlite_e2e.rs`.

**Delete:** `crates/sc-cron/src/sqlite.rs`, `sqlite_scope.rs`, `sqlite_schema.rs`, `worker/store_calls.rs` (1,404 lines on develop), and `SqliteScheduleStore` from the facade (the manifest edit is g-contract's).

**Sources, in order:** `752438a`, `f84215e`, `8cb9421`, `921ccdc` (code only; `schema.rs`, `row.rs`, `async_store.rs` already landed in g-contract). **Adapt:** `CronStorage::new` bound to `StorageQuery<CronRow> + AtomicStorage`; the worker takes `Arc<dyn AsyncStore>`; a `ScheduleStore` reaches it through the blanket impl, so the worker has one path.

**Acceptance:** sc-cron's existing tests pass against the test double; REQ-CRON-0021's bounded-query tests (limit, ascending id, selection) pass; `cargo tree -p sc-cron -e normal` lists no database client; crate tests and clippy green.

**Lines:** about -90, estimate: +199 measured at `921ccdc` less `row.rs` and `schema.rs` (290) that g-contract carries.

**Does not close:** cron on a real database (g-apps).

## g-cron-blocking (wave 4)

**Requirements:** REQ-CRON-0020 (blocking statements). **ADRs:** ADR-RUN-0023, -0013.

**Owned paths:** `crates/sc-cron/src/blocking/cron_storage.rs`, `crates/sc-cron/src/blocking/cron_storage/**`.

**New:**

```rust
pub struct BlockingCronStorage;
impl BlockingCronStorage {
    pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self
    where A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static;
}
impl ScheduleStore for BlockingCronStorage { /* every method of the 0.4.0 trait */ }
```

**Acceptance:** every `ScheduleStore` method is exercised against the blocking test double, including the bounded-query rules of REQ-CRON-0021; the file names no SQLite type and opens no connection (`rg -n "rusqlite|SharedDb|Connection" crates/sc-cron/src/blocking` prints nothing); crate tests and clippy green with `--features blocking`.

**Lines:** about +930, estimate (largest item without a measurement; if the built size passes +930, pyr cuts or it goes to Rand).

**Does not close:** the blocking store on real SQLite (g-apps runs one blocking round-trip).

## g-write-rate (wave 5)

**Requirements:** NFR-DBSQ-0001. **ADRs:** ADR-RUN-0015, -0023.

**Owned paths:** the write benchmark target under `crates/sc-runtime-db-sqlite/benches/**` and its campaign script; exact files named from the `benchmark-run` skill when the bead starts.

**Acceptance:** on the controlled host (`atmbench`), the median write rate is at least 46,000 writes/s, at least the atm-core median in the same campaign, with zero write errors and every `Ok` write present at the end; results published per the `benchmark-run` skill. A failed run is reported as failed, never rerun to green.

**Lines:** 0 production (benchmark code).

## g-apps (wave 5)

**Requirements:** REQ-RUN-0333 (SQLite and cron statements), REQ-RUN-0326, REQ-CRON-0004, -0020. **ADRs:** ADR-RUN-0023, -0019.

**Owned paths:** `template/**`, `crates/sc-cron/tests/sqlite_e2e.rs`.

**Delete:** `template/crates/store-sqlite/**` and the SQLite paths of `template/crates/store-adaptor/**`; the template's own cron database open in `template/crates/daemon/src/cron.rs`.

**Acceptance:** a generated SQLite app stores through `sc-runtime-db-sqlite`; a generated daemon with cron passes its application database's storage to `Scheduler::open`; generation rejects cron with the no-database layout; one table management function runs `sc_cron::SQLITE_SCHEMA` and the README names it; one round-trip test per row type; `crates/sc-cron/tests/sqlite_e2e.rs` runs `CronStorage` and `BlockingCronStorage` on `SharedDb`; the generated app's `cargo tree` lists no `sqlx-sqlite` and one `libsqlite3-sys`.

**Lines:** 0 counted (sc-lint counts no template file, measured).

**Does not close:** REQ-RUN-0333's server-engine statements (sqlx, D6).

## Not in waves 3-5

`count` and `delete` (run-jt55, run-qi3a): wait for Rand. D6 (sqlx), D7 (removals including `060f0f8`).

## Plan total (counted production lines against develop)

Wave 2 about +2,500 (measured +2,512 for items 1 and 2); waves 3-5 about +2,115 (515 + 620 + 140 - 90 + 930). About **+4,600**, inside the plan's +4,390 to +4,900.
