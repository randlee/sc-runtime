# sc-runtime-db-sqlite Architecture

**Status:** Active as of 2026-12-04. Binding decision: [ADR-RUN-0023](../architecture.md). This file replaces the 0.4.0 text (ADR-RUN-0012 writer), which described a blocking writer this crate no longer exports.

## What this crate is

The SQLite adapter of the storage port `sc-storage`. One handle, `SharedDb`, owns one SQLite database: a file or an in-memory database. With the cargo feature `async`, `SharedDb` implements `sc_storage::Storage<T>` for every row type and `sc_storage::AtomicStorage`. The SQLite machinery under the port was copied from `atm-core` at commit `08db61f4` (`src/lib.rs`). The crate is a workspace member and its manifest sets `publish = false`.

## Public surface

Every item that another crate can name (`src/lib.rs`):

| Item | Kind | Notes |
|---|---|---|
| `SharedDb` | struct, `Clone`, `Debug` | The handle. No public field. `Debug` prints the target only. |
| `SharedDb::new(path, observability, reader_lanes)` | fn | Takes `impl AsRef<Path>`, `Arc<dyn SqliteObservability>`, `SharedReadPoolConfig`. Returns `Result<SharedDb, StorageError>`. Not async. Creates the missing parent directory of `path`. |
| `SharedDb::open_in_memory_with_observability(observability)` | fn | Takes `Arc<dyn SqliteObservability>`. Returns `Result<SharedDb, StorageError>`. Not async. Uses the default `SharedReadPoolConfig`. |
| `SharedReadPoolConfig` | struct, `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `Default` | No public field and no public function. A caller can build only the default value. |
| `SqliteObservability` | trait, `Send + Sync` | `emit(&self, SqliteObservabilityEvent) -> Result<(), StorageError>` is required. `emit_or_warn` is provided: it logs a failed `emit` through `tracing`. |
| `SqliteObservabilityEvent` | struct, `Debug`, `Clone` | Public fields `action`, `outcome`, `message`, `error_code` (`Option<StorageErrorKind>`), `queue_wait_ms`, `run_time_ms`, `queue_depth`. Constructor `new(action, outcome, message, error_code)`. |
| `SqliteObservabilityOutcome` | enum, `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq` | Variants `Failed`, `Timeout`. `as_str()` gives `"failed"` or `"timeout"`. |
| `async_impl` | module, feature `async` | Holds `SqliteDatabase`, a re-export of `SharedDb` under a second name, and the two trait implementations. |

Cargo features (`Cargo.toml`): `default = ["async"]`. `async` enables `sc-storage/async`, `tokio/time` and `tokio/macros`. `blocking` enables `sc-storage/blocking` and nothing else: no item of this crate is behind `blocking`.

The constructors return the code `DBSQ.OPEN` on failure. They open native connections and start threads before they return.

## Threads

| Thread | Name | Started | Owns |
|---|---|---|---|
| Writer | `atm-sqlite-writer` | by the constructor | The receiving end of the write channel and a current-thread Tokio runtime with the timer enabled. |
| Transaction bridge | `sqlite-transaction-bridge` | by the first transaction that needs the write connection | The receiving end of the transaction channel. |
| Reader workers | `atm-sqlite-shared-reader-<id>` | by the constructor, 8 by default | One read connection each and the receiving end of its own queue. |

The one write connection sits in a `std::sync::Mutex` (`SerialWriterQueue`, `src/writer/mod.rs`). The writer thread locks it for one batch. The bridge thread locks it for one transaction. No other thread uses it outside tests. Clones of a `SharedDb` share the writer, the bridge and the reader pool. Short-lived helper threads join a worker at shutdown or watch a reader that passed its deadline.

The writer thread calls `block_on` on its own runtime twice per batch, to wait for the first request and to collect the batch (`src/writer/batch.rs`). ADR-RUN-0011 point 1 bans `Runtime::block_on` in production code, and point 7 of that ADR is the exception for exactly these two calls. Each of the two calls carries this same-line comment, which `scripts/adr_run_0011_grep.py` accepts: `/* allow: dedicated writer OS thread drives its own current-thread runtime, not a Tokio worker; copied from atm-core 08db61f4 (owner 3 Dec) */`. The function `writer_loop` also carries `sc_lint(allow(SCB-RUNTIME-006))` with a reason. The bridge and the reader workers run no future: they call `blocking_recv`.

## Write path

`Storage::write` and `Storage::delete` (`src/async_impl/mod.rs`, `src/writer/`):

1. The caller's task validates the row type, the key and the values. A refused value returns an `STO.*` error and nothing is sent.
2. The request is sent on the write channel, a bounded Tokio channel of capacity 256 (`CHANNEL_CAPACITY`). The send waits up to 10 s (the admission deadline).
3. The caller awaits the reply for up to 10 s more (the reply deadline). A reply deadline that expires does not cancel the request: the writer may still commit it.
4. The writer thread takes the first request, then collects further requests with a budget of 1 ms (`BATCH_TIME_BUDGET`). It takes every queued request at once and calls `yield_now` between arrivals. It checks the budget only when the channel is empty, so a batch ends when the channel is empty and the budget has passed; requests that keep arriving join the batch. It does not sleep.
5. The batch runs in one `BEGIN IMMEDIATE` transaction. Each member runs in its own savepoint. A member that fails, or panics, loses its savepoint and gets its own error. The other members stay in the transaction, when SQLite kept the transaction open. A failed member is not run again. If SQLite itself rolled the transaction back, no member of the batch is stored and every member receives an error.
6. The writer commits the transaction and only then sends the replies. If the commit fails, every member whose statement succeeded receives the commit error.

At shutdown the writer answers queued requests it will not run with a `Closed` error, runs `PRAGMA wal_checkpoint(PASSIVE)`, and exits. The drop of the last owner waits up to 5 s for the thread.

## Transaction path

`AtomicStorage::transaction` (`src/async_impl/transaction.rs`, `src/transaction.rs`, `src/transaction/bridge.rs`). The producer runs on the caller's task and is called once per call. The crate starts no retry. Each row method of the handle sends one typed command to a native thread and awaits its reply.

- **Read-write.** The request is sent on the transaction channel (capacity 256) with a 10 s admission deadline. From admission, the whole run has a 10 s deadline. The bridge thread calls `SharedDb::with_transaction`: it locks the write connection, opens `BEGIN IMMEDIATE`, and serves the commands inside one savepoint. Each write runs in a nested savepoint, so a failed statement leaves the earlier ones in place. The final reply is sent after the outer commit. A failed outer commit returns `DBSQ.COMMIT`. Writer batches wait while a transaction holds the connection.
- **Read-only, file database.** The transaction runs on one reader worker, in one deferred transaction on that worker's connection, so every read sees one snapshot. The whole run has the reader request deadline.
- **Read-only, in-memory database.** The transaction runs through the bridge on the write connection, bounded by the reader request deadline.
- **End without commit.** A producer error sends a rollback. A dropped future, a producer panic or an expired deadline drops the command channel, and the native side rolls back. The native side looks for the dropped channel once, before it starts the commit; a drop after that point does not stop the commit. If SQLite itself rolls the transaction back, every later command of that transaction receives the error that caused it.

## Read path

`Storage::read`, `read_all`, `read_where` and `count` run on the reader pool (`src/reader_pool.rs`). Defaults, all private: 8 workers, a total queue depth of 32 (4 per worker), a 10 s request deadline, a 250 ms interrupt grace, at most 8 quarantined workers, a 5 s shutdown join, and a validated cap of 32 connections.

A request goes to the next ready worker that has queue room. If none has room, the call fails at once with `DBSQ.QUEUE_FULL`. The request deadline covers the wait in the queue and the query. At the deadline the caller gets `DBSQ.DEADLINE_EXCEEDED`, and a statement that is still running is interrupted through its SQLite interrupt handle. A worker that is still busy after the interrupt grace is quarantined. It exits when its statement returns, and a new worker with a new connection replaces it.

For a file database a read connection is opened with `SQLITE_OPEN_READ_ONLY`. An in-memory database is one shared-cache database with a URI that is unique in the process, so its read connections are opened read-write and see the writer's committed rows. Every read connection then sets `query_only=ON`, `trusted_schema=OFF` and `defensive=ON`.

## Connection settings

Set on every connection (`configure_connection`, `src/shared_db.rs`): a busy timeout of 2.5 s (a 3 s budget less a 500 ms margin), double-quoted string literals off for DML and DDL, and `foreign_keys = ON`. The write connection also sets `journal_mode = WAL` for a file database, fails to open if SQLite reports another mode, and sets `cache_size` to 32 MiB. None of these is a caller option.

## SQL text

The crate builds every statement (`src/writer/ops.rs`). Table and column names are double-quoted, with an embedded quote doubled. Column values are bound parameters. Key predicates, filter conditions and orders use `COLLATE BINARY`. `write` is an `INSERT ... ON CONFLICT (key) DO UPDATE` whose update applies only when the stored key equals the new key under binary comparison. A write whose key holds a null first deletes the row with that key, because a SQLite unique key does not conflict on null.

## Error translation

The error type of every fallible public function is `sc_storage::StorageError`. Validation errors (`STO.*`) are returned before a request is sent. All other errors carry one of six codes (`src/constants.rs`). Two functions build them: `storage_error` (`src/error.rs`) for errors of the copied machinery, and `native_error` (`src/transaction.rs`) for errors of the transaction commands. A plain write or a write through a transaction handle that stores no row returns `DBSQ.SQLITE` with the kind `Constraint` (`written`, `src/writer/ops.rs`).

| Code | Meaning (text of `storage_error`) | Raised when |
|---|---|---|
| `DBSQ.OPEN` | SQLite database could not be opened | A constructor fails. The bridge thread cannot start. |
| `DBSQ.CHANNEL_CLOSED` | SQLite operation channel is closed | The write channel, a reply channel or a transaction channel is closed. |
| `DBSQ.QUEUE_FULL` | SQLite operation capacity is exhausted | The reader pool has no room. A write request or a read-write transaction reaches its admission deadline before being sent. |
| `DBSQ.DEADLINE_EXCEEDED` | SQLite operation did not complete within its wait budget | The reply deadline of an admitted write, a read deadline or a transaction run deadline expires. SQLite reports busy or locked at the begin or commit of a writer batch on a file database. |
| `DBSQ.COMMIT` | SQLite transaction commit failed | The commit of a transaction or of one of its savepoints fails. |
| `DBSQ.SQLITE` | SQLite operation failed | Any other failure, including a failed statement, a failed `BEGIN IMMEDIATE` of a bridged transaction, and a failed commit of a writer batch. |

The recovery text of `DBSQ.CHANNEL_CLOSED` names the public `SharedDb::new` constructor.

Kind (`sqlite_kind` and `writer_kind`, `src/error.rs`):

| Cause | `StorageErrorKind` |
|---|---|
| SQLite busy or locked | `Timeout` |
| SQLite disk full or read-only | `Unavailable` |
| SQLite constraint violation | `Constraint` |
| rusqlite `Utf8Error`, `InvalidColumnType`, `FromSqlConversionFailure`, `IntegralValueOutOfRange` | `SchemaMismatch` |
| A generated statement that SQLite refuses to prepare with its generic error code (a missing table or column) | `SchemaMismatch` |
| A closed channel | `Closed` |
| A full queue or an expired deadline | `Timeout` |
| Anything else | `Other` |

`retryable()` is true for the code `DBSQ.QUEUE_FULL` and false for every other `DBSQ.*` code (`retryable`, `src/error.rs`). The crate never builds the kind `Conflict`. Each `DBSQ.*` error from these two functions carries a source.

## What this crate is not

- It does not create or alter a table and stores no schema version. The consumer creates its tables (REQ-STO-0002).
- It has no blocking API and no `BlockingStorage` implementation. The folder `src/blocking/` holds one private error type.
- No public function takes SQL text.
- It has no public open options: no public constant, no public field and no setter for a capacity, a deadline, a pool size or a pragma.
- It does not run a producer twice.
- It defines no row type outside its tests.
