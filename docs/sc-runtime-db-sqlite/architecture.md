# sc-runtime-db-sqlite Architecture

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg); amended 2026-12-07 for phase-h (run-3f8d.16). Decisions: ADR-RUN-0023 and ADR-RUN-0026 in `docs/architecture.md`. Requirements: [requirements.md](requirements.md).

## What this crate is

The SQLite implementation of the storage traits of `sc-storage`. Its SQLite code is a copy of atm-core's SQLite storage (the `SharedDb` writer, reader pool and connection policy) at atm-core commit `08db61f4`, brought into this repository as commit `4aee24a`.

## Source of truth

The copied code is the design. This file does not restate it: a description written beside the code becomes a second source that drifts. A difference from the copy is made only for a requirement in [requirements.md](requirements.md) and is listed here, with its reason, by the change that makes it.

## Phase-h storage contract

Amended 2026-12-07 (phase-h, ADR-RUN-0026, REQ-DBSQ-0021, REQ-DBSQ-0022, REQ-DBSQ-0101). This section is the current design; the wave sections below are the history of the copy and are amended where they described the replaced contract.

- `SharedDb` implements the `sc-storage` traits `Reader<T>`, `Writer<T>` and `Transactional`, and `SqliteTx` implements `Tx`, `SqlReader` and `SqlWriter`. The cargo feature `async` compiles the async forms (`sc_storage::Reader<T>` and the others); the cargo feature `sync` compiles the sync forms (`sc_storage::sync::*`) and the module `sync` of this crate. `Storage`, `StorageQuery`, `AtomicStorage` and their blocking forms no longer exist.
- The ports live in `src/ports`: one macro body (`ports/body.rs`) written once and instantiated by `ports/async.rs` and `ports/sync.rs` on the existing owned native transaction driver.
- `Transactional::transaction` opens one exclusive `SqliteTx` on the writer bridge, commits when the closure returns `Ok` and rolls back otherwise, and reruns the closure only after `WriteConflict`, with the five-attempt cap. A rolled-back transaction returns the closure's error or the SQLite error that ended it; there is no `RolledBack` error kind. `Transactional::transaction` has no read-only mode. `SharedDb::read_snapshot` (cargo feature `sync`) and `SharedDb::read_snapshot_async` (cargo features `sync` and `async`) provide one: a synchronous closure receiving `&mut dyn sync::SqlReader` (not the async root `SqlReader`) runs in one `BEGIN DEFERRED ... COMMIT` on a pooled reader thread and holds a reader slot for its whole duration. The reader authorizer refuses `BEGIN`, `COMMIT`, `ROLLBACK`, savepoints, `ATTACH`, `DETACH`, pragmas with an argument (writes, and reads such as `table_info(x)`) and `pragma_*()` table functions with `STO.INVALID`; argument-less read pragmas such as `PRAGMA query_only` work.
- `SqlReader::query` is raw SQL on `SqliteTx` and refuses any statement SQLite does not report as read-only (`writer/ops.rs`, "SqlReader requires a read-only statement"). `SqlWriter::execute` runs a parameterized write in the same transaction. While raw SQL is prepared or run, the authorizer in `src/sql/raw_guard.rs` denies transaction, savepoint, pragma, attach and detach statements and is cleared before the writer is reused.
- The crate-root exports are `SharedDb`, `SharedReadPoolConfig`, `SqliteObservability`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`, `ReaderLaneMetricsSnapshot`, `ReaderLanesMetricsSnapshot`, `SqliteTx`, `SqlReader` and `SqlWriter`, plus the module `sync` with the cargo feature `sync` (REQ-DBSQ-0021).
- Sync calls made on a native writer or bridge thread are still refused with `DBSQ.BLOCKING_CONTEXT`.

## Phase M differences from atm-core at `08db61f4`

For REQ-DBSQ-0023 and REQ-DBSQ-0028, the SQLite adapter uses `sc_error::Error`
with the codes declared by `sc-storage`. The source fragments in `src/copied`
remain unchanged. These changes supersede the older error mappings below.

| Files | Difference and reason |
| --- | --- |
| `error.rs`, `shared_db*.rs`, `writer/`, `batch.rs`, `reply.rs`, `observability.rs` | The serial writer and replies carry the storage error directly. Native errors remain attached as sources. The SQLite operation code stays available to observers and in the `adapter_code` detail. An unaccepted submission reports retryable `STO.TIMEOUT`. A missing reply after admission reports `STO.UNAVAILABLE` and warns that the write may have committed. |
| `reader_pool.rs`, `read_lane_error.rs`, `snapshot_read.rs`, `sql/raw_guard.rs` | Reader saturation reports `STO.TIMEOUT`, expiry or worker loss reports `STO.UNAVAILABLE`, and closure reports `STO.CLOSED`. The source preserves the lane failure. A write attempted during a snapshot read returns `STO.INVALID` (REQ-DBSQ-0031). |
| `ports/`, `transaction.rs`, `transaction/bridge.rs` | Both transaction drivers call `sc_storage::retry_conflict` after rollback. Only `SQLITE_BUSY_SNAPSHOT` among SQLite lock failures maps to `STO.CONFLICT`. Ordinary busy and locked failures return `STO.UNAVAILABLE`. The fifth conflict remains retryable by the caller (REQ-STO-0113). |

## Differences from the copy

The following changes implement REQ-DBSQ-0023. The initial import
[4aee24a](https://github.com/randlee/sc-runtime/commit/4aee24a) records
the exhaustive source-line deviation table against atm-core
`08db61f4f4e5057b1f6b77301a9a6766b2224a1d`. Subsequent changes are listed below.

| Files | Difference | Reason |
| --- | --- | --- |
| Imported tree at `4aee24a` | ATM message/task/schema handlers and domain fixtures were removed; generic row operations and local error/observability paths replace ATM-specific dependencies. | Keep this crate independent of ATM's application schema. The source-to-copy changes are enumerated in that commit's deviation table. |
| Copied files at `b98c850` | Rustfmt only. | Workspace formatting. |
| `snapshot_read.rs`, `shared_db_reader_lanes.rs`, `sql/raw_guard.rs`, `writer/ops.rs` (REQ-DBSQ-0030/0031) | New file: the snapshot-read closure API on a pooled reader. The reader connection gets the shared raw-SQL authorizer at open, armed only while a `ReadOp` runs; `ReadOp::checked` is the one raw read constructor. | Public multi-statement reads in one snapshot without a side connection, and a closure that cannot end the transaction or change reader state. |
| `src/lib.rs` | Export only the approved facade items (amended 2026-12-07: the root exports listed in "Phase-h storage contract", per REQ-DBSQ-0021); wave 3 removes the old internal error aliases. | Approved public surface. |
| `src/shared_db_reader_lanes.rs`, `src/reader_pool.rs` | Make the shared handle, reader configuration and constructors public, using the visibility changes from `07cdd62`. | Allow another crate to open the copied database. |
| `src/shared_db.rs`, `src/shared_db_reader_lanes.rs`, `src/shared_db_support.rs` | Remove test gates from the existing shared-memory constructor's supporting paths, as in `07cdd62`. | Make the public in-memory constructor available outside tests; connection behavior is unchanged. |
| `src/reader_pool.rs` | Hold test workers with release channels, advance an explicit deadline after the worker-start handshake, and hold a small SQLite query through its progress callback before interruption. The unused tool-admission port and its capacity test were subsequently removed by the wave-2 prune. | Replace tool-capacity, quarantine and interruption tests that depended on sleeps, worker-start races or CPU duration. SQLite's C progress callback is used only in the test because the safe setter requires a mutable connection, whereas reader operations receive a shared reference. |
| `src/writer/mod.rs` tests | Poll pinned batch-collection futures to `Pending` before clock advances or input changes. | Remove reliance on task scheduling after `yield_now`. Writer production behavior is unchanged. |
| `src/writer/ops.rs`, `src/ports/` (phase-h waves 3-4) | The write path checks a stored row count inline instead of through the removed `stored`/`written` helpers. A typed insert validates its returned row and generated key inside the statement savepoint (`ReadOp::validate`) before the savepoint is released (run-faw6.41). | Simplification (wave 3); a refused insert must roll back its trigger effects (docs/sc-runtime-db-sqlite/architecture.md, failed statements roll back their own savepoint). |

`Cargo.toml` and the native-library resolution fixture retain the imported
dependency policy. The fixture pins its versions; integration retained its `a681535` lock,
validated with `cargo check --locked`. Removing the cache feature in .74
subsequently removes only orphaned cache packages from both lockfiles,
retaining all remaining package versions.
Only the workspace lock was regenerated during the integration merge.

The typed adapter and its file/shared-memory row fixtures come from `07cdd62`.
Its base read/write tests retain scalar, composite, NULL-key refusal, invalid-value
and refused-write coverage. Wave 3 restores delete cases and count assertions with their live async callers. The wave-2 query port restores the source's bounded-query
and text/null-order cases through `StorageQuery<T>` (amended 2026-12-07: now through `Reader<T>::select` with a `Query`) and checks rejection of
query values reused for a row type that lacks their columns.
The same source commit fixes refused writes before savepoint completion in
`writer/ops.rs`, preventing a rejected write from committing trigger effects.

The following table describes the wave-2 prune at `a681535`, pyr ruling `01M92HBF9GYW21PBJJH0MGACK4` (`run-e0mn.47`):

| Files | Removed copied items | Reason |
| --- | --- | --- |
| `src/reader_pool.rs` | Reader metric snapshots, checkpoint-health reporting and its three unread fields, tool-class admission and its unused semaphore, and synchronous submit ports. | No production caller. Remove only the items named by the `8fe1c94` diagnostics. Live counters and queue, deadline, quarantine, worker and shutdown controls remain unchanged; retained tests read the same counters directly. The tool-capacity, synchronous-compatibility and two metrics-only tests leave with those removed reader ports. |
| `src/shared_db.rs` | Uncalled compatibility/startup/tool reads, synchronous transaction entry, writer-op wrapper, error wrapper and target-path accessor. | Restore a method from `b98c850` only alongside a later production caller. The unused synchronous connection-borrow helper and its three tests leave with that compatibility port. |
| `src/shared_db_reader_lanes.rs` | Unread observer field, target accessor and unused test opener. | The writer retains its observer and owns the same serial queue; remove the handle's unused observer and queue aliases. |
| `src/shared_db_support.rs` | `ensure_column`. | Schema management belongs to the application; no library caller. |
| `src/writer/mod.rs` | Blocking submit/retry interval, synchronous reply variant and unused contention signal. | No synchronous consumer in this wave. Retained writer tests use the real asynchronous submission path and oneshot replies. |
| `src/writer/ops.rs` | Held count/delete variants, constructors, count decoding and associated SQL branches. | The wave-2 hold ended in wave 3 when the async count/delete callers restored these branches. Raw SQL operations were then test-only fixtures for the native writer; amended 2026-12-07: phase-h makes raw SQL public through `SqlReader::query` and `SqlWriter::execute` on `SqliteTx` (REQ-DBSQ-0101). |
| `src/blocking/error.rs`, `src/constants.rs` | Unconstructed error variants/constructors and their unused vocabulary. | Keep the native statement error and its original source; later error work restores only what it calls. |
| `src/writer/stmt_cache.rs` | Uncalled cached-statement helper and imports. | No copied domain-specific statement method remains. |

No `allow(dead_code)` or `expect(dead_code)` suppressions are added. Later
work restores a deleted item from `b98c850` in the same commit as its caller.
The empty statement-cache seam retained by this prune was removed by .58 below.

The live reader-pool controls from `d833453` are retained. Quarantine decisions
read the live worker registry and quarantine atomics, not metric counters.
Run-2 review `.105.18` removes the production metrics left by this initial
prune; unit-only counters and notifications retain the existing controlled
regressions under `cfg(test)`. No metric is publicly exposed or required by
the storage contract. This does not import `060f0f8`'s changes to live
reader-pool behavior.

Run-2 `.105.18` also removes the unread in-flight/wait/execution counters and
their timestamps entirely. The remaining counter fixture, its ownership and
updates, and its notification seam are absent from normal builds. Native queue
admission, request deadlines, interruption fencing, quarantine/replacement and
shutdown decisions are unchanged. Later blocking replay must not restore
production metric updates merely to support tests.


### Review fixes after the prune

| Files / bead | Difference from the copy | Reason |
| --- | --- | --- |
| `writer/batch.rs`, `writer/ops.rs`, removed `writer/stmt_cache.rs` (.58) | Delete the empty statement-cache unit and forwarding arguments. | No operation uses a cached statement. SQL, savepoint and commit order are preserved. |
| `writer/batch.rs` (.60) | Clone batch errors directly, remove the unused target argument and clone wrapper. | Each caller receives an owned error; a pre-existing operation error still wins over a batch commit error. |
| `reader_pool.rs` (.63) | Delete the unused optional owned semaphore permit and class-submit wrapper; keep `submit_at`. | All callers passed `None`. Run-2 `.105.8` subsequently removes the unused tool-class configuration and its validation; no tool-class admission port remains. |
| `reader_pool.rs` (.59 / B2) | Inject a private quarantine dispatcher. Production still waits on the OS-thread grace timer; tests explicitly invoke the pending check. Test-only frozen native time, reclamation signals, queue notification and lifecycle gates replace watchdog races, wall budgets and yield polling. | Test outcomes follow explicit inputs and signals. Quarantine before release and reclaim before watchdog cover both outcomes; parallel reads rendezvous, queue tests hold the worker, and live SQLite interruption holds a VM through its progress callback. |
| `reader_pool.rs` (.61) | Replace separate active flag / request-ID atomics with one mutex-protected optional ID. Hold it across ID comparison and interrupt or quarantine CAS, and across worker activation or clearing/status observation; release it during SQL. | Prevent an expired request interrupting its successor or quarantining an already-reclaimed worker. Gated tests check the handler fence, completed SQL, reclamation and subsequent real SQL in that order. |
| `reader_pool.rs` (.69) | Extract active execution and reclamation into `handle_active_request`, keeping admission in `run_worker`. Lock, counter and test-gate ordering is preserved. | Pass the function-length gate without allowances or baseline changes. |
| `reader_pool.rs` (.71, .73) | Exit-count tests inject a completion-driven join waiter with failure-only hang guards; a held worker and zero deadline separately prove detachment. Round-robin selection uses a cycling iterator instead of addition/indexing. | Remove shutdown-duration decisions from test outcomes and the production indexing panic path. |
| `Cargo.toml` (.74) | Remove the unused rusqlite `cache` feature and its stale comment after the .58 cache deletion. | No cached-statement API remains; native compile and resolution checks retain proof. |
| `observability.rs`, `shared_db_reader_lanes.rs`, `error.rs`, `async_impl/mod.rs` (.62 / B1) | Public observer `emit` and both public constructors return `sc_storage::StorageError`. A single internal `From<AtmError>` conversion is shared with the typed adapter, retaining the source. | A downstream crate can implement the observer and name constructor errors without exposing private ATM error types. Wave 3 refines classification. |
| `reader_pool.rs` (.68 / B7) | Store worker status as `AtomicBool` with exhaustive load; build constant nonzero sizes from `NonZeroUsize::MIN.saturating_add`; recover poisoned registry mutexes with `PoisonError::into_inner`. Test-only expects stay. | Remove copied production panic paths under NFR-RUN-0009. Registry ownership uses infallible moves and valid vector operations; no consumer SQL runs under the registry lock. Existing request-ID mutex recovery protects one optional value; no SQL runs under it. |
| `tests/external_observer.rs` (.62, .66 / B5) | Add downstream observer/constructor/typed-storage coverage and a file-backed `SharedDb::new` check reading `PRAGMA journal_mode = wal`. | Prove the exported contract and the copied WAL policy through real SQLite. |
| `README.md`, this document (.64, .67 / B3, B6) | Centralize dependencies and the source differences here; README links here. | Keep the copy's provenance and approved deviations with the architecture. |

The initial import removes ATM task/message/diagnostic schemas, admission,
committed-task envelopes, migration handlers and domain fixtures, while
retaining the source's writer thread, queueing, batching, connection pragmas,
checkpoint and bounded shutdown policy. Generic row operations replace domain
handlers. Wave 3 deletes the local error catalog and registry, retaining only live static codes and observability vocabulary. Owner constants (10 s writer reply, 3 s request budget) are local
copies. The native version/feature changes and test-only dependencies are
documented under Dependencies. Rustfmt at `b98c850` changes formatting only.

### Exact prune diagnostic map (.47)

The 30 unique diagnostics at `8fe1c94` map to these removals. Duplicate
production/test diagnostics refer to the same deletion, rather than extra scope.

| Diagnostic | Removed item(s) |
| --- | --- |
| 1–2 | `blocking/error.rs`: unconstructed `Open`, `ChannelClosed`, `QueueFull`, `DeadlineExceeded`, `Commit` variants and `commit`, `share`, `open` constructors, match arms and orphaned vocabulary. Native SQLite error/source remains. |
| 3–4 | `CheckpointStatus` variants/type and `load`, `from_result`, `as_option`. |
| 5–7 | `from_lanes`, `lane`, `iter`. The two reader metrics snapshot types were restored at `f0faaa6` and stay exported. |
| 8–9 | Only unread metric fields `lane`, `last_checkpoint_succeeded`, `current_wal_frames`, and their `snapshot` / `record_wal_health` methods. Live counter updates stay. |
| 10–11, 26 | `tool_class_slots`, allocation, metrics/health wrappers, unused tool-submit and blocking-submit ports and orphaned helpers. Four tests of deleted metric/tool/sync ports leave with them. |
| 12–13 | Uncalled `SharedDb` compatibility/startup/tool reads, synchronous connection/transaction wrappers, writer-op/error wrappers, `target_path` and `debug_assert_blocking_only`. Three synchronous connection-borrow tests and their orphaned instrumentation leave with that port. |
| 14–15, 27 | Unread handle `writer_queue` / observer aliases and target accessor; writer still owns queue/observer. |
| 16 | `ensure_column` schema helper. |
| 17–19 | Blocking writer retry constant, synchronous reply variant/send arm and submit entry. Async submission stays. |
| 20–24, 30 | Held delete/count variants, constructors, SQL branches and count decoder. Raw SQL becomes test-only (amended 2026-12-07: public again in phase-h through `SqlReader`/`SqlWriter`, REQ-DBSQ-0101). NULL key parts are refused (run-3f8d.27). |
| 25 | Uncalled cached-statement helper/imports; its empty unit seam was subsequently removed by .58. |
| 28 | Unused test-only `open_with_observability` opener. |
| 29 | Unused `signal_next_contention` setter, field and test-only branch. |


## Wave 3 typed errors (.49)

The classification rules from `2f3e118` and `49b09f4`, and the neutral code/recovery policy from `fb0924c` and `f0cff44`, now produce `StorageError` directly. The private `AtmError`, code registry, catalog and their Serde contract are deleted. The public observer event carries an optional static code string. Constructors, queue/reply helpers, batch replies and row operations retain typed errors rather than rendering and reclassifying them. Cloned errors share their original source through `sc-storage`'s `Arc`.

Native constraint failures are `Constraint`; busy/locked waits and deadlines are `Timeout`; SQLite's stale WAL snapshot is `WriteConflict`; native schema/decoding refusals are `SchemaMismatch`; read-only/full storage is `StoreUnavailable`; stopped writer/pool channels are `Closed`. Missing workers are `StoreUnavailable`, with `Other` reserved for the rest. Classification uses native error codes and typed lane outcomes, except for the explicitly approved missing-schema prefixes at prepare. Missing-table and missing-column prepare failures are `SchemaMismatch`; the mapper checks SQLite's stable `no such table` / `no such column` prefixes or the ` has no column named ` INSERT diagnostic in `SqlInputError` or `SQLITE_ERROR`. Other generic `SQLITE_ERROR` prepare failures, including an expression tree that exceeds SQLite's limit, are `Other`; other native codes retain their normal classification (including busy/locked `Timeout` and native schema `SchemaMismatch`). A real integer-overflow execution error also remains `Other`. Original native errors remain sources. Queue admission refusals and `WriteConflict` are retryable (variant names per phase-m D44); an accepted request's reply deadline is not.

Reader-operation errors pass through unchanged inside the lane result, avoiding the old string-only read-wrapper conversion. The same private clock seam supplies native deadline and queue timestamps; production still reads `Instant::now`, while tests hold a read, pause Tokio after the hold signal and explicitly advance expiry. The error port changes no SQL, savepoint, batching or commit order. The additional wave-3 interface ruling restores `WriteOp::Delete`, `ReadKind::Count`, their validation/SQL branches and the count decoder from `b98c850`, with the async `SharedDb` count/delete methods copied from `07cdd62` as their callers. Raw SQL remained test-only in wave 3 (amended 2026-12-07: phase-h makes it public through `SqlReader`/`SqlWriter`, REQ-DBSQ-0101). A file-backed test checks filtered count against read_where rows and delete true then false; blocking twins stay in wave 4. Existing ATM error serialization tests leave with that removed contract; native classification, public open/missing-table, retained-sender closure and held-read deadline tests replace that coverage.

### Wave 3 review differences

Run-2 `.150` bounds native reader test waits and joins with failure-only
`hexide-testing` guards. File query fixtures retain the dev-only hang budget,
with both in-memory and file-backed construction checked; count/delete query
coverage now runs on real Tokio time instead of the paused-native helper.
Timeout advice explicitly treats an accepted write as an unknown outcome that
may still commit and forbids automatic retry. A controlled admitted-message
fixture drives the retained work through the native batch commit after its
caller times out. Native trigger refusal also crosses the public writer reply
as `Constraint` with its original rusqlite source; the pre-existing typed
classification and public `Option<&'static str>` observability code need no
production change. Replacement-failure warnings retain the spawn error, and the queue/boundary
comments describe the actual ownership and dependency edges. Dedicated writer
`block_on` comments cite ADR-RUN-0011
point 6 and ADR-RUN-0023 for their local exception.

Run-2 `.139.5` corrects retained reader handles also present in atm-core
`08db61f4`: each reader publishes a completion flag after its final registry
update. Replacement removes signalled retired handles under the registry lock
and joins them after releasing it; unsignalled handles remain owned for shutdown.
This approved REQ-DBSQ-0023 / ADR-RUN-0023 divergence prevents completed native
thread handles accumulating across repeated replacements on one open pool.
Tests wait for explicit exit signals over twelve replacements, and hold a
quarantined reader while shutdown takes its handle before retirement.

| Files / bead | Difference from the copy | Reason |
| --- | --- | --- |
| Removed `blocking/error.rs`, `batch.rs`, `writer/ops.rs`, `error.rs` (.77) | Remove the intermediate native error wrapper. Native errors become `StorageError` directly, with their original source. | One typed error path without duplicate vocabulary or rendering. Mapping assertions and cases are retained. |
| `async_impl/mod.rs`, `writer/mod.rs` tests (.76) | Remove the repeated success check after the writer reply. | The native `ops::execute` check already refuses before savepoint commit; a real NOCASE-key/trigger test proves rollback before outer commit. |
| `test_util.rs` and feature wiring (.81) | The `test-util` feature enables the optional `hexide-testing` dependency and its named hang budget for non-deadline tests. Normal configuration defaults are unchanged; no public constructor exposes deadline setters. Shutdown expiry with that budget fails loudly. | External tests build the library without `cfg(test)`, so test helpers need an explicit feature. Because `hexide-testing` is an optional normal dependency, consumers enabling `test-util` include it in their production dependency graph; only the helper file is excluded from production line counts. |
| `batch.rs`, `writer/ops.rs`, `error.rs` (.83, .84) | Separate generated statement preparation from execution for schema classification; mark snapshot conflicts retryable. | Real missing-table write/read/count and WAL snapshot tests prove typed behavior without message parsing. Runtime errors and native sources are preserved. |
| `shared_db.rs`, `error.rs`, public error tests (.88) | Disable double-quoted-string fallback for DML and DDL on every writer/reader connection; restrict generic `SQLITE_ERROR` prepare-time schema classification to missing tables or columns, retaining other native classifications. | Unknown quoted columns must fail instead of becoming string data. Real write/read/read_all/read_where/count cases prove refusal, and an over-large filter proves other preparation errors stay `Other`. |
| `transaction.rs`, `transaction/bridge.rs`, `reply.rs`, async and blocking transaction adapters (.172.15) | The actor explicitly acknowledges an engine-aborted transaction; a failed terminal rollback instead returns a non-retryable uncertain-rollback error retaining its source. | A producer refusal alone cannot prove rollback, and a lost terminal reply must not be retried as a serialization conflict. |

## Wave 4 atomic units and blocking ports (.50)

`SharedDb::apply_schema` executes application-owned schema SQL through the existing serial writer queue. Async `AtomicStorage` (amended 2026-12-07: now `Transactional`) keeps the producer on its caller task and sends typed commands to a lazy native bridge. Public clones share one bridge owner; the bridge's private database view has an empty owner to avoid a cycle. The bridge adds one OS thread and a bounded 256-message admission channel when first used, and opens no additional SQLite connection. It runs the copied `with_transaction` over the existing writer connection. A terminal reply waits for the outer transaction to finish.

Each statement uses the same native read/write/insert/query/count implementation and savepoint functions for both drivers. A failed statement rolls back its own savepoint before its error reaches the producer; a producer can then commit the remaining statements. If SQLite aborts the entire unit, the native interpreter retains the first typed error, refuses later commands and preserves that source through completion. Amended 2026-12-07: phase-h has no read-only transaction mode; every `Transactional::transaction` runs on the writer bridge, and the wave-4 read-only units (deferred snapshot on the reader pool, writer bridge for memory databases, mutation refusal in read-only mode) are gone. Amended 2026-12-09 (owner ruling): the deferred snapshot read on the reader pool returns as `SharedDb::read_snapshot` and `SharedDb::read_snapshot_async` (REQ-DBSQ-0030, REQ-DBSQ-0031); `Transactional::transaction` still always runs on the writer. Inside a transaction, `SqlReader::query` refuses a statement that is not read-only.

Amended 2026-12-07: the sync forms `sc_storage::sync::Reader<T>`, `Writer<T>`, `Tx` and `Transactional` (formerly `BlockingStorage`, `BlockingStorageQuery` and `BlockingAtomicStorage`) are enabled by the cargo feature `sync` (formerly `blocking`) and run from a plain caller thread without a runtime. Ordinary blocking reads restore the copied reader-pool ingress; writes restore the copied writer `submit` port. Blocking atomic units use the same bridge, commands, statement functions and commit acknowledgement as async units. They wait synchronously and must not run on a writer/bridge thread or an async runtime worker. Native writer/bridge thread names are detected and refused with `DBSQ.BLOCKING_CONTEXT`. The producer's values remain on its caller thread.

Async read-write admission and producer expiry use the copied ten-second writer budget; async read-only expiry used the reader-pool request budget (amended 2026-12-07: read-only units are gone). Expiry before producer completion is `DBSQ.DEADLINE_EXCEEDED`, and cancellation closes the command sender so the native unit rolls back. Blocking admission and statement reply waits use the copied writer bound. Once a terminal command is submitted, both drivers await the actual SQLite outcome without substituting a deadline for a completed commit. Native execution and lock waits keep the copied behavior. Both drivers rerun only `WriteConflict`, with the contract doubles' five-attempt cap; other errors are returned without a retry. The same bounded shutdown policy remains in force.

Wave-4 review fix `.101` removes `ReplySlot::is_closed`: standard blocking senders cannot query receiver liveness, and command-channel closure already drives producer cancellation and RAII rollback. The bridge catches native-operation unwinds, closes the active caller's reply and preserves rollback before reuse. Blocking-context errors name a separate native caller thread as recovery. Tests hold the real commit hook while advancing the async producer clock, then release to successful commit or native veto; blocking tests exercise both terminal outcomes through the same bridge. The schema-code test executes a SQLite UDF returning `SQLITE_SCHEMA`, proving native execution-code classification without claiming that normal DDL defeats automatic reprepare. The facade then had five root exports: storage traits are implementations, and `apply_schema` is a method on `SharedDb`, as confirmed by the architect. Amended 2026-12-07: the root exports are now those listed in "Phase-h storage contract" (REQ-DBSQ-0021).

| Files | Source / difference | Reason and proof |
| --- | --- | --- |
| `transaction.rs`, `transaction/bridge.rs`, `reply.rs`, `async_impl/transaction.rs` | Copy the command/savepoint protocol from `8c12261`, plus the read-induced abort latch from `5eba89a`; preserve the typed error policy from `fb0924c`/`f0cff44` through the current `StorageError` mapper. Remove obsolete ATM/native-wrapper conversions. | Caller-borrowing atomic producers, per-statement isolation, retained abort cause and final commit acknowledgement. Real SQLite transaction, cancellation, snapshot, deferred-commit and read-induced rollback cases retain their assertions. |
| `shared_db.rs`, `shared_db_reader_lanes.rs`, `writer/mod.rs`, `reader_pool.rs`, `writer/ops.rs` | Restore only live queue/transaction/target, synchronous ingress and insert/descriptor paths from `b98c850`/`8c12261`; existing async count/delete stay. Add `apply_schema` on the serial queue. | Both trait sets share one database and statement layer. Plain-thread blocking conformance and repeated `IF NOT EXISTS` schema application prove the public ports. |
| `blocking_impl/mod.rs`, common driver/bridge and reply code | Both trait implementations use one command driver/admission path. Restore only the Sync reply transport from `d680655`; remove its redundant Waiting/Drop machinery after queued/active cancellation tests prove native rollback and bridge reuse. | A borrowed SQLite connection cannot implement the contract's `Send` driver. Native channels preserve that bound without another connection or interpreter. |
| Both driver ports, `writer/ops.rs` | Remove repeated post-reply `written` checks, use one rows-output decoder and one plain conflict retry-decision function. | The shared native check already refuses before savepoint commit; a NOCASE-key/trigger regression proves side-effect rollback before outer commit. Async/blocking producer conflict cases prove retry-once success and exhaustion after five attempts. |
| Test-only bridge completion hook and shared `test_util::HangGuard` | Native completion signals after outer transaction cleanup. The paused-clock deadline case waits for producer entry, advances expiry, awaits rollback completion, resumes the clock and proves a later write commits. Reuse the existing OS-only hang guard so advancing Tokio time cannot expire the test's own guard. | Deterministic deadline ordering without scheduler/load assumptions. The helper remains in the dev-only excluded test utility file; production budgets are unchanged. |
| Writer path tests | Controlled real batches prove savepoint isolation, deferred commit-failure fanout, typed panic replies, post-admission reply expiry and shutdown drain/join. A test-only typed panic operation drives the existing native catch/rollback path. | Restore the write-path regression coverage required by the phase plan; no production fault selector or timing-based success criterion. |

The conformance suites run against real `SharedDb` instances in async, both-feature and true blocking-only builds. The copied SQLx resolution fixture retains the native-library policy. Its cache-only graph change restores `hashlink 0.12.2` for the live `prepare_cached` insert caller, retaining other package versions. The `functions` dev feature supports the controlled `SQLITE_IOERR` read rollback tests; those tests do not claim a physical disk failure.

## Native batch rollback correction (.161.4)

The atm-core `08db61f4` batch loop can continue after a trigger's
`RAISE(ROLLBACK)` ends its outer transaction. Later savepoints then become
outermost and their release can durably commit writes whose replies report
failure. After each queued operation the writer now checks native autocommit
state. If the outer transaction ended, it discards the stale wrapper without
another SQL command, fails earlier successes with the rollback cause, retains
operation-specific errors, and explicitly fails remaining unattempted work.
Normal batch order and commit-before-success replies are unchanged. Real
SQLite regressions cover rollback at each of three operation positions, both
reply types, audit rollback, and successful reuse in the next batch. This is
a defect correction under REQ-DBSQ-0023; write-rate impact is measured separately.

## Refused delete correction (.161.24)

The copied/restored delete path accepts zero SQLite changes as absence, but a
`BEFORE DELETE` trigger can retain the row with `RAISE(IGNORE)` after writing
an audit row. For a zero-change delete the native operation now checks the
same full-key predicate inside its existing savepoint. A retained key returns
a typed, non-retryable `Constraint` refusal; dropping the failed savepoint
rolls back earlier trigger effects. A genuinely absent key still returns
false and an ordinary deletion still returns true. File-backed public async
and blocking regressions verify all three outcomes and the audit rollback.

## Dependencies

With neither `async` nor `sync` (amended 2026-12-07; formerly `blocking`), the crate has no store API and compiles empty; the crate and its public-API integration tests share that feature gate.

The copy at atm-core `08db61f4` requires `tracing` for reader and writer diagnostics and `sc-lint-attributes` for the copied writer's single dedicated-runtime allowance. Wave 3 removes `serde` and the `serde_json` test dependency with the last ATM error serialization use. `rusqlite` supplies native SQLite with `bundled`, `hooks` and the restored `cache` feature and default features disabled; version 0.43 retains the native-library security floor and resolves alongside SQLx 0.9.1. Tokio drives bounded queues, replies, deadlines and the dedicated writer runtime; `sc-storage` owns the consumer traits and public error type. `tempfile` and Tokio test utilities are test dependencies. This crate and the generated `store-sqlite`, `daemon`, `service` and `cli` crates enable `test-util` through dev-dependencies for SQLite tests. This replaces the writer reply and reader deadlines with the hang guard. Consumers that enable the feature also include the optional `hexide-testing` dependency.

### Wave 5 conformance corrections (.165)

The transaction conformance case now applies matching and excluding filters
inside the open transaction, retaining the existing full-key, duplicate-key,
count, ordering and post-commit assertions. The memory adapter's forced-commit
conflict hook is exercised directly: the producer restarts, the injected conflict
is consumed, and one final row remains. SQLite additionally calls the shared
retry-bound case with its existing five-attempt cap (four retries); no retry
policy changes. Transaction trait documentation requires an adapter-documented
finite cap and no longer advertises a nonexistent transaction delete operation.

| Files / finding | As-built correction | Reason |
| --- | --- | --- |
| `writer` errors / REQ-QA-W3-018 (.165) | A disconnected or shutdown owner returns `Closed`; a caught operational panic returns `StoreUnavailable` (renamed by phase-m D44). | Pyr ruling 01M93ZTAHWG4VE4Z6Z2YEM930K preserves the current classifications; the archived wave specification is not amended. |

The existing SQLite OS hang watchdog moves unchanged in mechanism to
`hexide_testing::HangGuard`, used directly by SQLite and sc-storage unit tests
through dev-dependency edges. Memory commit-gate predicates still follow
explicit park/release signals; both wait directions have a failure-only 1800 s
budget matching `hexide_testing::HANG_GUARD`. Their public conformance kit keeps
no normal helper dependency. Without `test-util`, the writer reply deadline stays
10 s. The `test-util` feature replaces it with `HANG_GUARD` and enables an
optional normal `hexide-testing` dependency that only `test-util` turns on.

Reader operations now catch an operation panic before it can unwind the native
worker and strand a single-worker pool. A deterministic test drives a real panic
then executes a real SQLite query through that same one-worker pool. Writer
panic replies retain supported string payloads as their error source, while the
existing rollback, next-operation and shutdown assertions stay unchanged.
Recovery advice distinguishes startup resource failures from path/configuration
errors and explicitly treats a lost admitted-mutation reply as an unknown
outcome. Reader-only failures receive read-specific advice; classifications,
stable codes and retry flags are preserved.

### Schema transaction cleanup (.172.7)

`apply_schema` checks native autocommit before releasing the existing serial
writer guard. A script that leaves a transaction open is rolled back: a failed
script retains its original native error; an otherwise successful unclosed
script returns a non-retryable typed refusal. Application-owned schema SQL and
explicit completed transactions remain supported. File-backed async/blocking
regressions drive `BEGIN`, partial DDL and failing DDL or an unmatched `BEGIN`,
then inspect schema through a separate connection and prove a later migration
and typed write/read work on the same handle. There is no new connection or
implicit schema wrapper transaction.

### NULL key parts (run-3f8d.27): Filter::key refuses a NULL key part in every adapter; the nullable replacement and insert paths are removed. Native CHECK and missing-table errors keep their SQLite source.
