# phase-g waves 3-6: cut from the boundary map

pyr, 5 Dec 2026. Wave 2 (items 1, 2, 4a) is in flight and not re-cut. This file is the only statement of the contract and of each bead; `plan-d1-d5.md` keeps measured history only.

**Base:** wave 2's frozen head `8bb1e25` (`run-2ma1` at `8fe1c94`, the dead-code deletion `a681535`, run-4v9v, and the #282 merge of integrate/phase-g `8608d43`, which brings phase-f-4's `StorageError` with the `Arc` source and `with_shared_source`). **Counter:** `sc-lint lint line-counts` prod. **Records:** `d66ea3f` plus ADR-RUN-0023 v0.2.0 (`2fad161`). Figures say *measured* (sc-lint on a named tree), *diffstat* (git, not sc-lint) or *estimate* (with its basis).

## Gates before wave 3 dispatch

1. **Records on `origin/develop`** (checked by sha before dispatch; PR #277 is closed unmerged, so a new records PR from `records/phase-g-minimal` carries them). Condition: ADR-RUN-0023 passes judge-jev (it does, at `f23258f`); the other amended records (ADR-RUN-0012, -0013, -0018, -0301, REQ-RUN-0005, -0308, NFR-RUN-0002, the sc-cron architecture and requirements lines; edits at `f23258f` and `fff3d9d`) carry their phase-g edits, and their older judge-jev failures or import errors are either fixed by a records-cleanup bead or waived by Rand in writing (asked via arch-ai, 5 Dec). No silent waiver:
   - ADR-RUN-0023 v0.2.0 (`2fad161`, decisions 7-12) plus decision 13: a blocking producer runs on the caller's thread holding the serial writer connection, with no deadline; the caller bounds it (stated non-guarantee).
   - ADR-RUN-0012 and ADR-RUN-0013 marked superseded in part by ADR-RUN-0023: sc-cron stores through `sc-storage` on the application's database instead of its own SQLite file and its own writer.
   - REQ-RUN-0005's dependency table gains `sc-runtime-db-sqlite -> sc-storage` and `sc-cron -> sc-storage`.
   - Done on `records/phase-g-minimal` at `e878b8b`: ADR-RUN-0023 (decisions 7-13) passes judge-jev. ADR-RUN-0012, ADR-RUN-0013 and REQ-RUN-0005 carry the edits and now import cleanly, but do not pass judge-jev: they lack Alternatives and Consequences sections (the ADRs) and separate MUST statements (the REQ), defects older than this phase. They are not claimed as passing; their rewrite is a records-cleanup bead outside phase-g.
2. **run-qi3a (`delete`) and run-jt55 (`count`): RELEASED** (Rand decision 3, 4 Dec: 'Filtered read, count and delete are in'; relayed by arch-ai 5 Dec 00:06). The contract carries both from wave 3; g-sqlite implements them.
3. **Critical path 4: APPROVED** (arch-ai 5 Dec 00:06 under Rand 00:04: D4 is done only when sc-cron's old SQLite store code is deleted, so wave 6 stays).
4. **Records cleanup:** run-qneg (runt) rewrites the older records in parallel with wave 3; wave 3 code does not wait. If they do not pass judge-jev by morning, the waiver goes to Rand then.

## Boundary map

| Boundary | Contract change | Edges |
|---|---|---|
| `sc-storage` | Async atomic unit as `3494e17`; its blocking twins; blocking storage traits split as the async ones; in-memory conformance doubles exported under `conformance`; `StorageError` source `Arc` (`eec2d8d`). Features `async` (default), `blocking`, `conformance`. | gains dependent `sc-cron` |
| `sc-runtime-db-sqlite` | Typed errors; `AtomicStorage` and the blocking traits for `SharedDb`; `SharedDb::apply_schema`. Tokio stays a non-optional dependency: the copied writer and reader pool use it internally. | `sc-storage` |
| `sc-cron` | Features `async`, `blocking = ["async"]`; `AsyncStore` public; `CronRow`, `SQLITE_SCHEMA`; `CronStorage` (wave 4); `BlockingCronStorage` (wave 5); `SqliteScheduleStore`, `rusqlite` removed and default narrowed to `async` (wave 6). | gains `sc-storage`; loses `rusqlite` |
| `template` | Generated SQLite apps keep their layouts; their stores and cron run on `SharedDb`. | consumer of all three |

## Wave table

| Wave | Bead | closure_type | target_boundary | difficulty | must_follow (artifact) |
|---|---|---|---|---|---|
| 3 | **g-storage-contract** | contract | sc-storage | hard | wave 2 (`Storage<T>`, `StorageQuery<T>`) |
| 3 | **g-sqlite-errors** | boundary | sc-runtime-db-sqlite | normal | wave 2 (`SharedDb` on `Storage<T>`) |
| 4 | **g-sqlite** | boundary | sc-runtime-db-sqlite | hard | g-storage-contract (`TransactionDriver`, `BlockingTransactionDriver`, both atomic traits, both conformance suites); g-sqlite-errors (typed `error.rs` and `writer/**` classification from `fb0924c`/`f0cff44`; observer `emit` returning `StorageError`) |
| 4 | **g-cron** | boundary | sc-cron | hard | g-storage-contract (both trait sets, `MemoryStorage`, `BlockingMemoryStorage`) |
| 5 | **g-apps** | integration | template | hard | g-sqlite (`AtomicStorage`, `apply_schema` on `SharedDb`); g-cron (`CronStorage`, `SQLITE_SCHEMA`) |
| 5 | **g-cron-blocking** | boundary | sc-cron | normal | g-cron (`store_core`, `tests/store_parity.rs` table); g-storage-contract (`BlockingMemoryStorage::hold_commit`) |
| 5 | **g-write-rate** | integration | sc-runtime-db-sqlite | normal | g-sqlite (the final write path) |
| 6 | **g-cron-retire** | integration | sc-cron | normal | g-apps (template no longer opens `SqliteScheduleStore`); g-cron-blocking (`BlockingCronStorage`) |

**Waves 3-6: critical path 4** (g-storage-contract, g-cron, g-apps, g-cron-retire; the store's removal must follow its last user, the template), **width 3 (2, 2, 3, 1), sprint count 8.** **Phase-wide:** wave 2 is hl4j -> 2ma1 -> run-e0mn.47 (one crate, every file shared, serial by the one-owner rule) with run-4v9v (closed, tests only) and side beads run-e0mn.43, .45 (other crates); critical path 7 from wave 2's start (hl4j, 2ma1, .47, then the four above); sprint count 12 (4 + 8) plus the two side beads. Old item beads run-eqhr, run-8zxd, run-6yee, run-qtgj, run-c17v, run-twly, run-y80p are superseded by these eight when they are filed.

Every wave ends with quality-mgr and `hexide-bd-reviewer --aggressive` on the frozen head. Every wave head builds and passes `cargo test --workspace`: no bead leaves a consumer red for a later wave.

**One owner per file per wave.** Wave 3: `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml` to g-storage-contract; `crates/sc-runtime-db-sqlite/**` (except `examples/`), `boundaries/sc-runtime-db-sqlite/**`, `Cargo.lock` to g-sqlite-errors. Wave 4: `crates/sc-runtime-db-sqlite/**` (except `examples/`) and `boundaries/sc-runtime-db-sqlite/**` to g-sqlite; `crates/sc-cron/**`, `boundaries/sc-cron/**`, `Cargo.lock`, and the `sc-cron` entry of `boundaries/sc-storage/sc-storage.toml` `allowed_dependents` to g-cron. Wave 5: `template/**`, `tests/unit/generation/**`, `scripts/new_project.py` to g-apps; `crates/sc-cron/src/blocking/cron_storage.rs`, `crates/sc-cron/src/lib.rs`, `crates/sc-cron/tests/store_parity.rs`, `crates/sc-cron/tests/blocking_cancel.rs`, `boundaries/sc-cron/**` to g-cron-blocking; examples to g-write-rate. (g-apps needs no root lock: the template is its own workspace.) Wave 6: g-cron-retire.

**Dead code** (wave 2 ruling): no bead adds `allow(dead_code)` or `expect(dead_code)`. Clippy `-D warnings` runs with default features, `--features blocking` and `--all-features`, all targets; from g-sqlite (wave 4) on, also `-p sc-runtime-db-sqlite --no-default-features --features blocking` (the blocking-only build, 36 dead-code errors at `8bb1e25`; QA #282). A bead that calls a copied item deleted in wave 2 restores it from `b98c850`, as copied, in the commit that adds the caller; all such restores are in g-sqlite (wave 4). `WriteOp::Delete` and the reader metrics stay deleted unless run-qi3a is released.

## g-storage-contract (wave 3)

**Requirements:** REQ-STO-0001, -0003, -0004, -0005, -0006, -0012. **ADRs:** ADR-RUN-0023 decisions 7-10.

**Owned paths:** `crates/sc-storage/**`, `boundaries/sc-storage/**`, `sc-lint.toml`. run-j3ym (conformance exclusions and `tests/unit/boundaries/test_conformance_is_dev_only.py`) lands before wave 3; this bead adds only the blocking suite's paths to its exclusions.

**Manifest `boundaries/sc-storage/sc-storage.toml`:** facade adds the items in Signatures and `conformance`; `allowed_dependents` does not add `sc-cron` here (no edge yet; g-cron adds it with the edge, pyr wave 3 ruling); `allowed_test_double_paths` adds `crates/sc-storage/src/conformance.rs`, `crates/sc-storage/src/async_impl/conformance/**`, `crates/sc-storage/src/blocking/conformance/**`.

**Move:** `read_where`, `count`, `delete` from develop's `BlockingStorage<T>` to `BlockingStorageQuery<T>`, signatures unchanged.

**Sources:** `3494e17` as it is; `e65dde6`. `eec2d8d`'s `error.rs` (needed by `3494e17`'s `#[derive(Clone)]`, else E0277, measured) is already on the base through the #282 merge, byte-identical (git diff), so it is not picked. Trial on the wave-2 tree: picks clean, `cargo check --all-features` passes.

**Signatures:**

```rust
// feature async: 3494e17 crates/sc-storage/src/{transaction.rs, async_impl/transaction.rs}, unchanged
pub enum TransactionMode { ReadOnly, ReadWrite }                              // ADR-RUN-0023 d9
#[non_exhaustive] pub struct TransactionSpec;
impl TransactionSpec { pub fn new(name: impl Into<String>, mode: TransactionMode) -> Self; pub fn name(&self) -> &str; pub const fn mode(&self) -> TransactionMode; }
pub struct RowDescription { pub table: &'static str, pub columns: &'static [&'static str], pub key_columns: &'static [&'static str] }
impl RowDescription { pub fn of<T: StorageRow>() -> Self; }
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
    fn count(&self, filter: &Filter) -> Result<u64, StorageError>;
    fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError>;
}
// async StorageQuery<T> gains the same two as futures: count(&self, filter) -> u64, delete(&self, key) -> bool (run-jt55, run-qi3a)
pub trait BlockingTransactionDriver { /* transaction_aborted and the five operations, returning Result directly */ }
pub struct BlockingTransaction<'t>;  // new(&'t mut dyn BlockingTransactionDriver, mode), finish; the five operations
pub trait BlockingAtomicStorage: Send + Sync {
    /// Commits on Ok, rolls back on Err, runs `producer` again when the driver reports a conflict.
    fn transaction<R, F>(&self, spec: TransactionSpec, producer: F) -> Result<R, StorageError>
    where F: FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>;
}
impl StorageError { pub fn with_shared_source(self, source: Arc<dyn Error + Send + Sync>) -> Self; }  // eec2d8d, already on the base 8bb1e25 (#282 merge)
// first commit of this bead, so g-sqlite-errors can build on it (pyr ruling, wave 3):
#[derive(Clone)] pub struct StorageError;          // clones share the Arc source; for errors reported to several waiters
pub enum StorageErrorKind { /* existing */, Unavailable } // already #[non_exhaustive], so additive; no worker or owner can take the request now, retry may succeed (Closed stays for shut down)

// feature conformance: the doubles and suites other crates test against
pub mod conformance {
    pub struct MemoryStorage;          // async: Storage, StorageQuery, AtomicStorage for any StorageRow; `fail_next_commit_with_conflict()`; `hold_commit() -> CommitGate` parks the next commit; `CommitGate::wait_parked()` returns once a transaction is parked, `release()` lets it commit
    pub struct BlockingMemoryStorage;  // the blocking twin
    pub fn run_async_suite<A>(make: impl Fn() -> A);     // as 3494e17's suite
    pub fn run_blocking_suite<A>(make: impl Fn() -> A);  // new
}
```

**New test code:** the blocking suite and `BlockingMemoryStorage`, twins of `3494e17`'s (352 measured), about 300, estimate. Under `[line_counts.exclusions]` in `sc-lint.toml` (Rand's ruling 3): `crates/sc-storage/src/conformance.rs`, `crates/sc-storage/src/async_impl/conformance.rs`, `crates/sc-storage/src/blocking/conformance.rs`, and the exact path of every file this bead adds under `async_impl/conformance/` or `blocking/conformance/`. sc-lint 0.8.9 `[line_counts.exclusions]` matches exact paths only (verified by runl; a `/**` glob matches nothing), so each new file is listed by name, and acceptance includes a line-count run showing every conformance file excluded.

**Acceptance (boundary:sc-storage):** builds with default features, `--features blocking`, `--no-default-features --features blocking`, `--all-features`; sc-lint boundary validation clean; both suites pass against both doubles and cover commit on Ok, rollback on Err, rerun after `fail_next_commit_with_conflict` (REQ-STO-0003), a write rejected in read-only mode, `insert` failing on an existing key, `count` matching `read_where`'s filter, `delete` returning true then false for the same key (async and blocking), `hold_commit` parking a commit until `release()` on both doubles (`BlockingMemoryStorage::hold_commit` is the twin), `read_where` filter, order and limit in a transaction and outside one (REQ-STO-0012, ADR-RUN-0023 d8), typed errors (REQ-STO-0004).

**Lines:** about +310: async +195 measured (trial sc-storage 358 to 905, of which 352 conformance), error +0 (on the base), blocking about +115, estimate (the async transaction file is 152 measured; the twin has no future plumbing).

## g-sqlite-errors (wave 3)

**Requirements:** REQ-STO-0004, REQ-DBSQ-0021, -0023, -0028. **ADRs:** ADR-RUN-0023.

**Owned paths:** `crates/sc-runtime-db-sqlite/**` except `examples/**`; `boundaries/sc-runtime-db-sqlite/**`; `Cargo.lock`.

**Sources:** `2f3e118`, `49b09f4` (pick clean on the wave-2 trial tree, `cargo check --all-features` passes, measured); the `error.rs`, `writer/**`, `constants.rs`, `async_impl/mod.rs` and `async_impl/tests.rs` hunks of `fb0924c` and `f0cff44`. Nothing from `8c12261`: each of its items arrives with its caller in g-sqlite. **First task:** apply this split on the wave-2 head and record measured lines in the bead; above +200 it comes back to pyr.

**Change:** wave 2 already made the constructors and observer `emit` return `StorageError` through one coarse mapping (QA #282 B1, run-e0mn.62); this bead replaces that mapping with the typed classification, deletes `AtmError` and its codes, and drops the `serde` dependency with its last use (boundary toml and the architecture.md dependency paragraph updated). The REQ-DBSQ-0023 difference list in `docs/sc-runtime-db-sqlite/architecture.md` records the typed errors.

**Cargo.toml:** no change (`blocking = ["sc-storage/blocking"]` is already present at `8fe1c94`).

**Acceptance (boundary:sc-runtime-db-sqlite):** every public fn returns `StorageError` (REQ-DBSQ-0028); `tests/errors.rs`, through the public facade only, asserts kind, code and `retryable()` for open failure (the database path is an existing directory: `SharedDb::new` creates missing parents, so a missing directory does not fail; the writer queue's open of a directory does) and SQLite failure (a statement on a missing table); in-crate `#[cfg(test)]` tests assert unavailable (the test drops the crate's `SqliteWriter` handle, whose `Drop` closes the writer channel, then submits through the remaining sender and asserts the typed unavailable error) and deadline (a `SharedReadPoolConfig` built in-crate, a read held by a `oneshot` the test owns, Tokio clock paused after the read signals it holds, then `advance` past the deadline), with no wall-clock bound (REQ-STO-0004); an observer implemented in `tests/` compiles against the facade; sc-lint boundary validation clean; tests and clippy per the dead-code rule.

**Lines:** about +165: +64 measured (`2f3e118`, `49b09f4`); the `fb0924c`/`f0cff44` share about +100, measured on the old base (item 3). The first task remeasures and publishes this bead's and g-sqlite's figures.

**count and delete, async (moved from g-sqlite, pyr wave 3 ruling):** g-storage-contract makes `StorageQuery::count`/`delete` required, and `SharedDb` already implements `StorageQuery` (run-2ma1), so wave 3 does not build without them. This bead restores `WriteOp::Delete`, `ReadKind::Count` and the count decoder from `b98c850`, as copied, with the async `count`/`delete` impls for `SharedDb` as their callers (no default trait bodies, no stubs). In-crate tests: `count` equals `read_where`'s row count for the same filter; `delete` returns true then false for the same key. It lands after g-storage-contract's trait commit. Lines: the restored items' size at `b98c850` plus the two impls, measured in the bead.

## g-sqlite (wave 4)

**Requirements:** REQ-STO-0001, -0003, -0004, -0005, -0006, -0012, REQ-DBSQ-0021, -0022, -0023. **ADRs:** ADR-RUN-0023 decisions 7-11.

**Owned paths:** `crates/sc-runtime-db-sqlite/**` except `examples/**`; `boundaries/sc-runtime-db-sqlite/**`.

**Sources:** all of `8c12261` (its `WriteOp::Insert`, `with_transaction(&mut Transaction)` and the rest); `5eba89a`; the `transaction/` and `tests/` hunks of `fb0924c` and `f0cff44`. Taken as copied, except that `native_error` moves to ungated `error.rs` so both drivers use it. Restores from `b98c850` (dead-code rule) for the items its callers need: writer `submit`, `Sync`, `SUBMIT_RETRY_INTERVAL`, the `blocking/error.rs` variants, `WriteOp`/`ReadOp` `Count`, `filter_sql` made `pub(crate)` (private `fn` at `8fe1c94` `writer/ops.rs:223`).

**Cargo.toml:** dev-dependency `sc-storage` with features `conformance` and `blocking`; `[[test]]` entries `conformance` (`required-features = ["async"]`) and `blocking_conformance` (`required-features = ["blocking"]`), added with their files.

**count and delete (released):** the async `StorageQuery::count`/`delete` for `SharedDb` land in g-sqlite-errors (wave 3, so wave 3 builds once g-storage-contract makes them required); this bead adds the blocking twins and runs the contract's count and delete conformance cases async and blocking.

**One statement layer:** the per-statement SQL (read, write, insert, read_where, count, each in its savepoint) is one set of synchronous `pub(crate)` functions over `&mut rusqlite::Transaction`, taken from `8c12261`'s `transaction.rs`; the async driver and the blocking driver both call it. Neither driver writes SQL.

**Manifest `boundaries/sc-runtime-db-sqlite`:** facade adds the storage trait impls and `apply_schema`.

**New code:** `blocking_impl/` (behind `blocking`): `BlockingStorage`, `BlockingStorageQuery`, `BlockingAtomicStorage` for `SharedDb`, a `BlockingTransactionDriver` over `SharedDb::with_transaction` and `SqliteWriter::submit`. `pub fn SharedDb::apply_schema(&self, sql: &str) -> Result<(), StorageError>` runs a batch on the writer connection. The REQ-DBSQ-0023 difference list in `README.md` gains the atomic unit and blocking traits.

**Producer bound** (ADR-RUN-0023 decision 11 as amended): read-only transactions: the read pool's `request_deadline` (default 10 s, `SharedReadPoolConfig`). Read-write transactions: `submit_begin`'s admission expiry and the writer reply expiry (`8c12261` `async_impl/transaction.rs:222-229`, read on that commit), the copied ten-second writer constant. Either ends with `DBSQ.DEADLINE_EXCEEDED` and rolls back.

**Acceptance (boundary:sc-runtime-db-sqlite):**
- `cargo clippy -p sc-runtime-db-sqlite --no-default-features --features blocking --all-targets -D warnings` passes: every item is gated to the features whose code calls it (the 36 errors at `8bb1e25`).
- `sc_storage::conformance::run_async_suite` and `run_blocking_suite` pass against `SharedDb`; the blocking suite runs from plain `#[test]` functions with no runtime entered, built with `--features blocking` and with `--no-default-features --features blocking` (REQ-DBSQ-0022: the caller needs no async runtime); `rg 'tokio|block_on|Handle::' src/blocking_impl` is empty.
- A statement that fails inside a transaction is rolled back alone and the producer receives its error; the producer then commits the rest (ADR-RUN-0023 d10), async and blocking.
- Deadline test, in `src/async_impl/transaction/tests.rs`: a read-write producer signals a `oneshot` once it is running (the test calls `tokio::time::pause()` only after receiving that signal, so no timer can auto-advance while begin waits on the writer thread) and then awaits a channel that is never sent; the test awaits that signal, then `advance`s past the writer reply expiry, asserts `DBSQ.DEADLINE_EXCEEDED`, awaits the bridge's rollback-complete signal, calls `tokio::time::resume()`, then writes and asserts the write commits. Each step awaits the previous one's result, so no ordering between threads is assumed.
- `apply_schema` run twice on one database succeeds both times with `IF NOT EXISTS` text.
- Conflict rerun is proven by the contract's double: SQLite's `BEGIN IMMEDIATE` writer does not conflict.
- sc-lint boundary validation clean; tests and clippy per the dead-code rule.

**Lines:** about +910, estimate: async about +620 (derived from measured counts: the trial with items 1, 2, 5 and the two clean error commits counts sqlite 3,817; less the trial's wave-2 3,064 and g-sqlite-errors' 164 leaves 589; conflicting hunks about +30); blocking about +125 (storage and query about +60, the async twin is 57 measured; the driver about +65, plumbing only over the shared statement layer); restores about +150 (the listed items' lines at `b98c850`, counted when the wave-2 deletion lands); `apply_schema` about +15. Above +1,050 it comes back to pyr.

- Write-path tests lost with the phase-f-4 adapter (QA #282 B4), on the rewritten path: `process_batch` savepoint isolation (one failed op rolls back alone, the rest commit), a commit failure reaches every caller in the batch, a panicking op closes its callers with a typed error, submit deadline expiry, shutdown drains queued work and joins the thread. All driven by controlled inputs (gates the test owns, paused clock), no wall-clock bound.

**Does not close:** cron on SQLite (g-apps).

## g-cron (wave 4)

**Requirements:** REQ-CRON-0001, -0004, -0005, -0019, -0020, -0021, NFR-CRON-0002, REQ-STO-0002. **ADRs:** ADR-RUN-0023 decision 12, -0013 (superseded in part), -0014, -0016, -0018.

**Owned paths:** `crates/sc-cron/**`, `boundaries/sc-cron/**`, `Cargo.lock`, and the consumer manifests and lockfiles that need the `async` feature: `crates/sc-cron-commands/Cargo.toml`, `crates/sc-cron-commands/tests/fixtures/minimal/Cargo.{toml,lock}`, `tests/contracts/phase-c/application-control/Cargo.{toml,lock}`, `tests/integration/cron-consumer/Cargo.{toml,lock}`, `tests/integration/cron-consumer/custom-context/Cargo.{toml,lock}`.

**Sources, in order:** `752438a`, `f84215e`, `8cb9421`, `921ccdc` (code; `schema.rs` keeps `SQLITE_SCHEMA` only, rewritten with `IF NOT EXISTS`; CI workflow hunks dropped). `SqliteScheduleStore`, `ScheduleStore` and `rusqlite` stay until wave 6, so `sc-cron-commands`, the template daemon and the 12 sc-cron test files that use them build unchanged.

**Features:** `sc-storage` dependency with `default-features = false`; `default = ["async", "blocking"]` (narrowed to `["async"]` by g-cron-retire), `async = ["sc-storage/async"]`, `blocking = ["async", "sc-storage/blocking"]`. Scheduler and worker under `async`. The consumers that set `default-features = false` add `features = ["async", "blocking"]` in this bead (they still use `ScheduleStore` and `SqliteScheduleStore` until wave 6), and g-cron-retire drops `blocking` from them when it moves them to `CronStorage`.

**Public surface:**

```rust
pub trait AsyncStore: Send + Sync {                          // 921ccdc async_store.rs:22, unchanged
    fn cooperative(&self) -> bool;                           // required; CronStorage and BlockingCronStorage return true (921ccdc async_store.rs:85)
    fn limits(&self) -> ScheduleLimits;                      // required
    fn attach_logger(&self, _logger: SharedCanonicalLog) {}  // defaulted
    fn execute(self: Arc<Self>, request: Request, context: Option<StoreOperationContext>) -> Reply;  // required
}
pub mod store { pub use crate::async_store::{Request, Reply, Value}; }  // each Request variant documents its reply type
#[cfg(feature = "blocking")] impl<S: ScheduleStore + 'static> AsyncStore for S { /* 921ccdc */ }
pub struct CronRow;  impl StorageRow for CronRow { /* table "sc_cron_schedule", key ["id"] */ }
pub const SQLITE_SCHEMA: &str;
impl CronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: StorageQuery<CronRow> + AtomicStorage + Send + Sync + 'static; }
```

This bead creates no file under `src/blocking/`: g-cron-blocking creates `src/blocking/cron_storage.rs` with its content and declares it in `lib.rs`, which it owns (pyr wave 4 ruling: an empty placeholder module is not a deliverable; run-qa #286 B8).

**Shared core** (`src/store_core/`): decisions only, as plain functions: name conflict given the found row; cap check given the active count; next id given the highest row; generation fence check; filter and order builders; row-to-schedule mapping. **Duplicated in each store, by design:** the operation sequences (create: read by name, count active, read highest id, insert; fenced update; set enabled; scan; read), about 20 transaction calls. `store_core` is `pub(crate)`, written for both stores; its blocking caller arrives in g-cron-blocking, and until then its async caller keeps every function live.

**Schema check** (docs/sc-cron/requirements.md amended with the records gate): the SQLite store's startup schema check is not carried into `CronStorage`: the application creates the table with `SQLITE_SCHEMA` (g-apps), and a missing or wrong table surfaces as the typed `StorageError` of the first operation (REQ-STO-0004).

**Manifest `boundaries/sc-cron/sc-cron.toml`:** facade add `AsyncStore`, `store`, `CronRow`, `SQLITE_SCHEMA`, `CronStorage`; `allowed_dependencies` add `sc-storage`; `allowed_test_double_paths` add `crates/sc-cron/tests/common/**` and `crates/sc-cron/src/test_adapter.rs`.

**Tests:** `tests/common/{memory,test_adapter}.rs` and `src/test_adapter.rs` adapted; targets that need `ScheduleStore` get `required-features = ["blocking"]`; new `tests/store_parity.rs`, `tests/third_party_store.rs`; dev-dependency `sc-storage` with `conformance` and `blocking` (passes `test_conformance_is_dev_only.py`).

**Acceptance (boundary:sc-cron):** `tests/store_parity.rs` runs one scenario table (create, duplicate name rejected, active-row cap, query limit with ascending id and selection, fenced update with a stale generation, set_enabled, replace, a failed producer leaving no row, a stored row over the decode limit rejected with a typed error) against `CronStorage` on `MemoryStorage`, written as a table that a second store can run; `tests/third_party_store.rs` implements `AsyncStore` outside the crate and the scheduler drives it; `cargo build` and `cargo test` pass in each separate-workspace consumer listed in owned paths; tests pass with default features and `--features blocking`; `cargo test --workspace` passes; sc-lint boundary validation clean; clippy per the dead-code rule.

**Lines:** about +1,500, estimate: `921ccdc` is +199 net against develop and deletes 1,295 SQLite lines that stay until wave 6, so its additions are about +1,494. **First task:** measure the additions with sc-lint on the picked tree with the SQLite files kept; above +1,700 it comes back to pyr.

**Does not close:** cron on a real database (g-apps); the blocking store (g-cron-blocking); the SQLite store's removal (g-cron-retire).

## g-apps (wave 5)

**Requirements:** REQ-RUN-0301, -0302, -0307, -0308 (as amended), REQ-RUN-0313 to -0324, -0326, -0331, -0333, NFR-RUN-0002 (as amended) (SQLite and cron statements), REQ-CRON-0001, -0004, -0020, -0021, REQ-STO-0003. **ADRs:** ADR-RUN-0023, -0019.

**Owned paths:** `template/**`, `tests/unit/generation/**`, `scripts/new_project.py`.

**Unpublished crates:** `sc-runtime-db-sqlite` is `publish = false` and the template pins `sc-cron = "0.4.0"`. The generation tests build the app with a `[patch.crates-io]` override to the workspace paths of `sc-storage`, `sc-runtime-db-sqlite` and `sc-cron`, written by `tests/unit/generation/**`; the template keeps its 0.4.0 pins, which the override satisfies with the workspace's 0.4.0 crates; the version bump is release work, not this phase.

**Change:** every REQ-RUN-0326 SQLite layout keeps its crates; `template/crates/store-sqlite/**`, `template/crates/store-adaptor-sqlite-mysql/**`, `template/crates/store-adaptor-sqlite-postgres/**`, `template/crates/store-adaptor/Cargo.sqlite-*.toml` and `template/crates/store-adaptor/src/engines/sqlite-*.rs` are rewritten to store through `SharedDb`; the template daemon (`daemon/src/cron.rs`, `composition.rs`, `tests/cron_environment.rs`) and `schema/src/lib.rs` stop using `SqliteScheduleStore` and build `CronStorage` over the application's `SharedDb` and pass it to `Scheduler::new_with_logger` (`Scheduler::open` takes a database path and stays the legacy store's constructor until g-cron-retire). The delete-row operation of REQ-RUN-0331 uses `StorageQuery::delete` if run-qi3a is released; otherwise REQ-RUN-0331 is amended first (gate 2).

**Acceptance (integration):** for each SQLite layout of REQ-RUN-0326 the generated app builds and its tests pass; it stores through `sc-runtime-db-sqlite`; generation rejects cron with the no-database layout; the app's table function applies every table statement of the app and `sc_cron::SQLITE_SCHEMA` through `SharedDb::apply_schema` at every start and the README names it; a test starts the app twice on one database; one round-trip test per row type, including delete; a generated cron test runs the scheduler over `SharedDb` through `CronStorage` (create, cap, bounded query, fenced update, rollback on a failed producer), with no separate cron file; no template file names `SqliteScheduleStore`; `cargo tree` lists no `sqlx-sqlite` and one `libsqlite3-sys`; `tests/unit/generation/**` pass.

**Lines:** 0 counted (sc-lint counts no template file, measured). Template size about -100 to +250, estimate: the SQLite store bodies shrink to calls on `SharedDb`; up to +250 for wiring and the cron test.

## g-cron-blocking (wave 5)

**Requirements:** REQ-CRON-0020 (`BlockingCronStorage` implements `ScheduleStore`), REQ-CRON-0021, REQ-STO-0003 on the blocking path. **ADRs:** ADR-RUN-0023 decisions 7, 12, 13.

**Owned paths:** `crates/sc-cron/src/blocking/cron_storage.rs`, `crates/sc-cron/src/lib.rs`, `crates/sc-cron/tests/store_parity.rs`, `crates/sc-cron/tests/blocking_cancel.rs`, `boundaries/sc-cron/**`.

**New code:** `BlockingCronStorage` over `BlockingStorageQuery<CronRow> + BlockingAtomicStorage`, calling `store_core` for every decision; only the operation sequences (about 20 transaction calls) are written. `lib.rs` re-exports it under `blocking`; the manifest facade adds it.

```rust
#[cfg(feature = "blocking")]
impl BlockingCronStorage { pub fn new<A>(adapter: A, limits: ScheduleLimits) -> Self where A: BlockingStorageQuery<CronRow> + BlockingAtomicStorage + Send + Sync + 'static; }
impl ScheduleStore for BlockingCronStorage { /* every 0.4.0 method */ }
```

**Acceptance (boundary:sc-cron):** `tests/store_parity.rs` runs its table against `BlockingCronStorage` on `BlockingMemoryStorage` with results identical to `CronStorage`'s; `tests/blocking_cancel.rs` runs the ADR-RUN-0018 cooperative-cancel cases against `BlockingCronStorage` on `BlockingMemoryStorage::hold_commit` (admission point: before commit; a cancel while parked rolls back and leaves the schedule unchanged; a cancel after release finds it committed: the test joins the blocking operation's thread after `release()` and only then cancels), with `wait_parked()` ordering every step before release; sc-lint boundary validation clean; `cargo test --workspace` passes; clippy per the dead-code rule.

**Lines:** about +300, estimate: a third of the 921 sc-lint prod lines of `storage/` adapter, create, fence, flags and scan at `921ccdc`. Above +400 it comes back to pyr.

## g-cron-retire (wave 6)

**Requirements:** NFR-CRON-0001, REQ-CRON-0001, -0020. **ADRs:** ADR-RUN-0023, -0018 (amended in part).

**vertical_rationale:** removing a public type is one change across its definition and every user; splitting it would leave a red wave head.

**Owned paths:** `crates/sc-cron/**`, `boundaries/sc-cron/**`, `crates/sc-cron-commands/**` (including `README.md:31` and `tests/fixtures/minimal/Cargo.lock`), `tests/contracts/phase-c/application-control/**`, `tests/integration/cron-consumer/**`, `tests/integration/release/test_standard_cron_commands.py`, `Cargo.lock` and the lockfiles under those test paths.

**Delete:** `src/sqlite.rs`, `src/sqlite_scope.rs`, `src/sqlite_schema.rs`, `src/worker/store_calls.rs`, the three `src/sqlite_cooperative_*tests.rs` files; `rusqlite`; `SqliteScheduleStore` from the facade and `rusqlite` from `allowed_dependencies`. Each cooperative-shutdown case in the deleted tests (ADR-RUN-0018) is listed in the commit and shown covered by a worker test or ported to `MemoryStorage`.

**Change:** `default` narrowed to `["async"]`. sc-cron's own tests that used `SqliteScheduleStore` (`sqlite_store.rs`, `worker.rs`, `row_limit.rs`, `observability_contract.rs`, `expr.rs`, `two_process.rs`, `observability_components.rs`, `python_hook.rs`, `hook_environment/{model,resolution}.rs`, `common/mod.rs`, `worker/lifecycle.rs`), the `scheduler.rs` doctest and the `logging_consumer` fixture move to `MemoryStorage`/`BlockingMemoryStorage`; the separate-workspace consumers (`sc-cron-commands` fixtures, application-control, cron-consumer, the release test) build `CronStorage` on `SharedDb`; cron-consumer also gains a test that calls `BlockingCronStorage` over `SharedDb` from plain `#[test]` functions (create, cap, bounded query, fenced update, rollback on a failed producer) and one runtime test that drives the scheduler over it (sc-cron itself may not depend on `sc-runtime-db-sqlite`, REQ-RUN-0005). cron-consumer's copy and registry mode and `graph_guard.py:18` are updated for the removed edge. **First task:** list each case of the three deleted `sqlite_cooperative_*tests.rs` files with the worker test or `hold_commit` port that covers it. Cooperative-shutdown cases of ADR-RUN-0018 are ported to `MemoryStorage::hold_commit()`, which parks a transaction before commit until the test releases it.

**Acceptance (integration):** `cargo tree -p sc-cron -e normal --all-features` lists no database client (NFR-CRON-0001); the ADR-RUN-0018 cases pass on `MemoryStorage::hold_commit()`; the consumers' tests and `tests/integration/release/test_standard_cron_commands.py` pass; `cargo test -p sc-cron` and `cargo test -p sc-cron --features blocking` pass after the default narrows; `cargo test --workspace` passes; sc-lint boundary validation clean; clippy per the dead-code rule.

**Lines:** about -1,300 production: `921ccdc` deletes 1,295 measured lines of SQLite store. Test edits about 12 files, about ±400 test lines, estimate.

## g-write-rate (wave 5)

**Requirements:** NFR-DBSQ-0001. **ADRs:** ADR-RUN-0015.

**Owned paths:** `crates/sc-runtime-db-sqlite/examples/storage_probe.rs`, `crates/sc-runtime-db-sqlite/examples/workload/**`, `docs/benchmarks/phase-g/write-rate.md`, the `[dev-dependencies]` table of `crates/sc-runtime-db-sqlite/Cargo.toml`, and `Cargo.lock` (dependency-list lines only).

**Sources:** `22a9129`, `fdb3192` (the examples need `chrono` and `serde_json`: take `22a9129`'s dev-dependency edges exactly; both crates are already in `Cargo.lock` at 0.4.45 and 1.0.154, so no version in `Cargo.lock` changes and nothing is added to production).

**Closure:** the bead closes on the wave-4-head campaign. The final-head campaign is a phase-close criterion run by run-lead with this bead's examples and report path, not a criterion of this bead.

**Campaign, predeclared:** host `atmbench` (ADR-RUN-0015); workload `examples/workload` defaults at `fdb3192`; baseline atm-core `08db61f`; 10 runs per side, A/B interleaved; report in `docs/benchmarks/phase-g/write-rate.md` with every run, the commit SHA, rustc version and host. 

**Acceptance:** the campaign on the wave-4 head: median at least 46,000 writes/s; at least atm-core's median; zero write errors. A failed campaign keeps the phase open and is never rerun to green.

**Lines:** 0 production (examples).

## Not in waves 3-6

D6 (sqlx), D7 (removals including `060f0f8`).

## Total (counted production lines against develop)

Wave 2 about +2,500 (items 1, 2, 4a, less the dead-code deletion, measured at its freeze). Wave-2 base at `8fe1c94`: sc-runtime-db-sqlite 3,067, sc-storage 348, measured (before the dead-code deletion). Waves 3-6: 315 + 165 + 910 + 1,500 + 300 - 1,300 = about +1,890; measured terms: 195, 6, 64, 199, 1,295 (589 is derived from measured counts). About **+4,400**, error about ±400.
