# sc-runtime-db-sqlite Requirements

**Status:** Active as of 2026-12-04. Decision: [ADR-RUN-0023](../architecture.md). The contract is [architecture.md](architecture.md). Records REQ-DBSQ-0001 to REQ-DBSQ-0005 (release 0.4.0) are superseded by the records below, and the numbers REQ-DBSQ-0006 to REQ-DBSQ-0017 are not used. A test path in this file is relative to `crates/sc-runtime-db-sqlite/`.

## REQ-DBSQ-0020: Workspace member and dependencies

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The manifest is the file `crates/sc-runtime-db-sqlite/Cargo.toml`. The cargo tree is the output of `cargo tree -p sc-runtime-db-sqlite -e normal --prefix none`. `sc-storage` is the workspace crate that defines the storage port.

**MUST statements:**

- `crates/sc-runtime-db-sqlite` MUST be a member of the workspace.
- The manifest MUST declare `sc-storage` with its default features off.
- The manifest MUST declare `rusqlite` with its default features off.
- The manifest MUST enable the `bundled` feature of `rusqlite`.
- The `[dependencies]` table of the manifest MUST name `sc-storage`, `rusqlite`, `tokio`, `tracing` and `sc-lint-attributes` and no other crate.

**MUST NOT statements:**

- The cargo tree MUST NOT list a crate whose name begins with `sqlx`.
- The cargo tree MUST NOT list a crate whose name begins with `serde`.
- The cargo tree MUST NOT list a crate whose name begins with `sc-observability`.
- The cargo tree MUST NOT list `sc-config`.
- The cargo tree MUST NOT list `sc-transport`.
- The cargo tree MUST NOT list `sc-command`.
- The cargo tree MUST NOT list `sc-runtime`.
- The cargo tree MUST NOT list `sc-cron`.

### Rationale

The crate is the SQLite adapter of the port, so `sc-storage` is its one workspace dependency. The `bundled` feature builds SQLite into the crate. The crates named in the MUST NOT lines sit above the adapter or belong to another engine.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `members` list of the root `Cargo.toml` holds `crates/sc-runtime-db-sqlite`.
- [ ] The manifest declares `sc-storage` and `rusqlite` with `default-features = false`, and the `rusqlite` features include `bundled`.
- [ ] The check named `sc-runtime-db-sqlite-tree` in `sc-lint.toml` exits 0.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0021: Public surface

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A public item is an item that another crate can name. The manifest is the file `crates/sc-runtime-db-sqlite/Cargo.toml`. A cargo feature is a named entry of the `[features]` table of the manifest. `StorageError` is the error type of `sc-storage`. An observer is a value of the type `Arc<dyn SqliteObservability>`.

**MUST statements:**

- The crate MUST export the struct `SharedDb`.
- `SharedDb` MUST implement `Clone`.
- `SharedDb::new` MUST take a path, an observer and a `SharedReadPoolConfig`.
- `SharedDb::new` MUST return `Result<SharedDb, StorageError>`.
- `SharedDb::open_in_memory_with_observability` MUST take an observer.
- `SharedDb::open_in_memory_with_observability` MUST return `Result<SharedDb, StorageError>`.
- The crate MUST export the struct `SharedReadPoolConfig`.
- `SharedReadPoolConfig` MUST implement `Default`.
- The crate MUST export the trait `SqliteObservability`.
- The crate MUST export the struct `SqliteObservabilityEvent`.
- The crate MUST export the enum `SqliteObservabilityOutcome`.
- The crate MUST export the module `async_impl`.
- `async_impl::SqliteDatabase` MUST be the type `SharedDb`.
- The default features of the crate MUST be `async` alone.

**MUST NOT statements:**

- `src/lib.rs` MUST NOT export a public item that this record does not name.
- `SharedReadPoolConfig` MUST NOT have a public field.
- The manifest of the crate MUST NOT declare a cargo feature.

### Rationale

One handle serves both constructors and both traits, so a consumer names one type. `SqliteDatabase` keeps the adapter's engine name for callers that use it. The pool configuration has no public field, so the limits stay inside the crate until a record adds an option.

### Success Criteria

**Acceptance Criteria:**

- [ ] `rg -n '^pub (use|mod|fn|struct|enum|trait|const|static|type) ' crates/sc-runtime-db-sqlite/src/lib.rs` prints four lines: the re-export of the three observability items, `pub mod async_impl;`, the re-export of `SharedReadPoolConfig` and the re-export of `SharedDb`.
- [ ] `rg -n '^\s*pub [a-z_]+:' crates/sc-runtime-db-sqlite/src/reader_pool.rs` prints nothing.
- [ ] The function `open` of `tests/conformance.rs` calls `SqliteDatabase::new` with a path, an observer and `SharedReadPoolConfig::default()`.
- [ ] The test `not_null_violation_is_constraint` of `tests/not_null_conformance.rs` calls `SharedDb::new`.
- [ ] The test `shared_memory_reads_observe_committed_typed_writes` of `src/async_impl/tests.rs` calls `open_in_memory_with_observability`.
- [ ] The test `bridge_is_lazy_shared_and_does_not_keep_its_owner_alive` of `src/async_impl/transaction/tests.rs` clones a `SharedDb`.
- [ ] `crates/sc-runtime-db-sqlite/Cargo.toml` has no `[features]` table, and `rg -n 'feature = "' crates/sc-runtime-db-sqlite` prints nothing.
- [ ] `cargo clippy -p sc-runtime-db-sqlite --all-targets --locked -- -D warnings` exits 0.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0022: Storage<T> and AtomicStorage on SQLite

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. The conformance suite is the set of test functions that `sc-storage` holds behind its cargo feature `conformance`. A key is the ordered list of the values of a row's key columns. A null key is a key that holds a null value. Two keys are byte-equal when each pair of values is equal under the SQLite collation `BINARY`.

**MUST statements:**

- `SharedDb` MUST implement `Storage<T>` for every row type.
- `SharedDb` MUST implement `AtomicStorage`.
- The tests of the crate MUST run the conformance suite against a `SharedDb` that is opened on a database file.
- `Storage<T>::write` MUST replace the stored row whose null key is the key of the new row.
- `Storage<T>::delete` MUST remove the stored row that has the given null key.
- `Storage<T>::write` MUST return an error when the table treats the new key as equal to a stored key that is not byte-equal to it.

**MUST NOT statements:**

- `Storage<T>::write` MUST NOT store a row that the validation of `sc-storage` refuses.
- `Storage<T>::write` MUST NOT change a stored row whose key is not byte-equal to the new key.

### Rationale

The port's records state what each method returns (REQ-STO-0001, REQ-STO-0003, REQ-STO-0012), and the suite tests it (REQ-STO-0006). Two points are particular to SQLite. A SQLite unique key does not conflict on null, so the adapter replaces by null key itself. A table may declare a key column with a collation that is not `BINARY`; the port compares text by bytes, so the adapter refuses to overwrite a row that only that collation treats as the same.

### Success Criteria

**Acceptance Criteria:**

- [ ] `tests/conformance.rs` runs these suite functions, each as its own test on a fresh database file: `write_read_replace_read_all`, `two_column_key_write_read_replace_read_all`, `text_with_quote_round_trips`, `read_where_one_condition_descending_limit`, `read_where_two_conditions`, `read_where_each_operator`, `is_null_and_is_not_null`, `text_byte_order`, `null_order_column_place`, `delete_keeps_row_sharing_first_key`, `equal_order_column_ascending_key`, `count_each_filter`, `delete_true_then_false`, `unknown_column_is_refused`, `transaction_read_where_honors_large_limit`, `transaction_commits_two_row_types`, `transaction_rolls_back_producer_error`, `transaction_handle_crud_and_queries`, `read_only_transaction_refuses_mutations`, `transaction_value_error_and_borrowed_producer`, `missing_schema_is_schema_mismatch`, `transaction_ignored_statement_error` and `constraint_failure_is_typed`.
- [ ] The test `not_null_violation_is_constraint` of `tests/not_null_conformance.rs` runs the suite function of the same name.
- [ ] The test `nan_and_wrong_key_are_rejected_before_submission` of `src/async_impl/tests.rs` writes a row whose real value is not a number, asserts the code `STO.INVALID_VALUE`, and reads no row.
- [ ] The test `nullable_composite_keys_replace_and_delete_the_full_identity` of `src/async_impl/tests.rs` writes a null key twice, reads one row for it, deletes it and receives true, deletes it again and receives false.
- [ ] The test `binary_conflict_identity_does_not_overwrite_a_nocase_key` of `src/async_impl/tests.rs` writes the key `A` over a stored key `a` in a `NOCASE` column, asserts an error, and reads the stored row unchanged.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0023: Writes run in batches and are answered after the commit

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A write request is one `Storage<T>::write` call or one `Storage<T>::delete` call. The write connection is the one SQLite connection of a `SharedDb` that changes rows. The writer thread is the thread named `atm-sqlite-writer`. The write channel is the bounded channel that carries write requests to the writer thread. A batch is the list of write requests that the writer thread runs in one SQLite transaction. The batch budget is the time the writer thread collects requests after the first request of a batch; it is 1 ms. A member is one write request of a batch. A banned call is a call that ADR-RUN-0011 point 1 names.

**MUST statements:**

- A `SharedDb` MUST open one write connection.
- The write channel MUST have a capacity of 256 requests.
- The writer thread MUST add to a batch every write request that is queued when it starts to collect.
- The writer thread MUST add to a batch a write request that arrives within the batch budget.
- The writer thread MUST end the collection of a batch when the write channel is empty and the batch budget has passed.
- The writer thread MUST run each batch in one `BEGIN IMMEDIATE` transaction.
- The writer thread MUST run each member in a savepoint of its own.
- The writer thread MUST reply to a member whose statement fails with that member's error.
- The writer thread MUST send the reply of each member after the commit of the batch.
- The writer thread MUST reply with the commit error to each member whose statement succeeded in a batch whose commit failed.
- The writer thread MUST reply with an error to every member of a batch whose transaction SQLite rolled back.

**MUST NOT statements:**

- The writer thread MUST NOT discard the statement of a member because the statement of another member failed, when SQLite kept the transaction of the batch open.
- The writer thread MUST NOT run a failed member again.
- Production code of the crate MUST NOT make a banned call that lacks a same-line `allow:` comment.

### Rationale

One commit acknowledges every write that arrived together, and no caller sees success before its row is durable. A savepoint per member keeps one caller's failure away from the others. The writer thread drives its own current-thread Tokio runtime with `block_on` on a thread that is not a Tokio worker; ADR-RUN-0011 point 7 permits exactly these calls, and both calls in `src/writer/batch.rs` carry the same-line allow. The writer checks the batch budget only when the write channel is empty, so requests that keep arriving join the batch that is being collected. A consumer table can make SQLite roll a transaction back by itself (`ON CONFLICT ROLLBACK`, a trigger with `RAISE(ROLLBACK)`); no member of that batch is stored, so every member is told so.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `writer_uses_256_slots_and_ten_second_deadlines` of `src/writer/tests/contract.rs` checks the actual default writer channel capacity is 256.
- [ ] The test `batch_uses_one_immediate_transaction_and_never_replays_failed_members` of `src/writer/tests/contract.rs` uses native authorizer events to assert one outer begin and one savepoint per member; peer write-lock and read probes before the first member distinguish immediate mode from deferred and exclusive. A denied member returns its own native error once, while the other members commit.
- [ ] The test `commit_failure_is_returned_to_all_successful_members` of `src/writer/tests/contract.rs` uses a native commit hook to reject the commit, asserts the same commit error reaches every successful member and no row persists, then proves a later batch succeeds.
- [ ] The tests `serial_writer_queue_reuses_its_one_connection_for_blocking_borrows` and `concurrent_blocking_borrows_share_the_serial_writer_connection` of `src/shared_db.rs` borrow the write connection 32 times and count no newly opened connection.
- [ ] The test `batch_collection_drains_all_currently_queued_writes` of `src/writer/mod.rs` queues 97 requests and asserts a batch of 97.
- [ ] The test `batch_collection_includes_write_received_before_deadline` of `src/writer/mod.rs` asserts a batch of 2.
- [ ] The test `batch_collection_leaves_write_received_after_deadline_for_next_transaction` of `src/writer/mod.rs` asserts a batch of 1 and one request still in the channel.
- [ ] The test `scalar_and_composite_round_trips_are_durable_and_isolate_full_keys` of `src/async_impl/tests.rs` counts the written row through a second SQLite connection after `write` returns.
- [ ] The test `acknowledged_write_is_visible_to_a_later_transaction` of `src/async_impl/transaction/tests.rs` reads an acknowledged row inside a later transaction.
- [ ] The test `engine_rollback_fails_the_entire_collected_batch_and_leaves_writer_usable` of `src/writer/tests/rollback.rs` runs a batch of three writes on a table with `ON CONFLICT ROLLBACK`, asserts the same constraint error for all three, counts no stored row, and stores a row in the next batch.
- [ ] The test `statement_abort_preserves_other_collected_batch_members` of `src/writer/tests/rollback.rs` runs the same batch on a table with `ON CONFLICT ABORT` and reads the first and third rows.
- [ ] `just adr-run-0011` (`scripts/adr_run_0011_grep.py`) exits 0.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0011

## REQ-DBSQ-0024: A write request ends at a deadline or with a typed error

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A write request is one `Storage<T>::write` call or one `Storage<T>::delete` call. The write channel is the bounded channel that carries write requests to the writer thread. The admission deadline is the longest time a write request waits for room in the write channel. The reply deadline is the longest time a write request waits for its reply after the write channel accepted it. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()`.

**MUST statements:**

- The admission deadline MUST be 10 seconds.
- The reply deadline MUST be 10 seconds.
- A write request that reaches the admission deadline before being sent MUST return the `StorageError` with code `DBSQ.QUEUE_FULL`.
- The kind of that `DBSQ.QUEUE_FULL` error MUST be `Timeout`.
- `retryable()` MUST be true on that `DBSQ.QUEUE_FULL` error.
- A write request that reaches the reply deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- The kind of the `DBSQ.DEADLINE_EXCEEDED` error MUST be `Timeout`.
- `retryable()` MUST be false on the `DBSQ.DEADLINE_EXCEEDED` error.
- A write request that finds the write channel closed MUST return the `StorageError` with code `DBSQ.CHANNEL_CLOSED`.
- The kind of the `DBSQ.CHANNEL_CLOSED` error MUST be `Closed`.
- `retryable()` MUST be false on the `DBSQ.CHANNEL_CLOSED` error.
- A `SharedDb` MUST accept a later write request after an earlier one reached the reply deadline.

**MUST NOT statements:**

- The crate MUST NOT cancel a write request that reached the reply deadline.
- The crate MUST NOT interrupt the SQLite statement of a write request that reached the reply deadline.

### Rationale

A caller never waits without bound. After the reply deadline the outcome is unknown, because the writer may still commit the request, so the error is not retryable and its recovery text tells the caller to check the database.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `writer_uses_256_slots_and_ten_second_deadlines` of `src/writer/tests/contract.rs` checks the default writer deadline field is ten seconds.
- [ ] The test `unadmitted_write_uses_the_ten_second_default_deadline` of `src/writer/tests/contract.rs` holds the channel full, remains pending after nine seconds of paused time and returns `DBSQ.QUEUE_FULL` after the tenth second.
- [ ] The test `admitted_write_uses_the_ten_second_default_reply_deadline` of `src/writer/tests/contract.rs` accepts the request and holds its reply, remains pending after nine seconds of paused time and returns non-retryable `DBSQ.DEADLINE_EXCEEDED` after the tenth second.
- [ ] The test `unadmitted_write_is_retryable_queue_full` of `src/writer/tests/errors.rs` holds the write channel full under paused time and asserts `DBSQ.QUEUE_FULL`, kind `Timeout`, `retryable()` true, recovery text stating the request was not accepted, and that the request was not sent.
- [ ] The test `closed_channel_and_controlled_queue_deadline_map_differently` of `src/writer/mod.rs` holds the write channel full under paused time, asserts the kind `Timeout` at a shortened admission deadline, closes the channel, and asserts the kind `Closed`.
- [ ] The test `caller_deadline_while_sqlite_is_busy_does_not_cancel_the_write` of `src/writer/deadline_tests.rs` asserts the code `DBSQ.DEADLINE_EXCEEDED`, the kind `Timeout` and `retryable()` false at the reply deadline, then reads the row of that request and the row of a later write.
- [ ] The test `caller_deadline_does_not_interrupt_a_recursive_writer_statement` of `src/writer/deadline_tests.rs` observes the statement still running after the caller received the deadline error.
- [ ] The test `public_copied_errors_use_neutral_sqlite_contract` of `src/error.rs` asserts the codes `DBSQ.DEADLINE_EXCEEDED` and `DBSQ.CHANNEL_CLOSED` for the internal timeout and closed errors, and `retryable()` false for both.
- [ ] The test `stopped_reader_workers_return_public_channel_closed` of `src/reader_pool/tests/errors.rs` stops every reader worker under test control and asserts the code `DBSQ.CHANNEL_CLOSED` and the kind `Closed` for a read, where a pool whose workers are all busy answers `DBSQ.QUEUE_FULL`.
- [ ] The test `closed_reader_reply_returns_public_channel_closed` of `src/reader_pool/tests/errors.rs` drops the reply sender of a read and asserts the code `DBSQ.CHANNEL_CLOSED` and the kind `Closed`.
- [ ] The tests `poisoned_reader_registry_recovers_for_public_reads_and_shutdown` and `unknown_reader_status_is_quarantined_with_typed_saturation` of `src/reader_pool/tests/errors.rs` poison the worker registry lock and store an unknown worker status, and assert that a read and a shutdown return without a panic (NFR-RUN-0009).
- [ ] The test `closed_and_expired_writer_paths_have_distinct_public_kinds` of `src/writer/shutdown_support.rs` asserts the kinds of the four writer errors.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0025: Transactions run on a native thread and commit before the reply

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A transaction call is one `AtomicStorage::transaction` call on a `SharedDb`. A producer is the caller's function that returns the future of a transaction call. A read-write transaction is a transaction call whose `TransactionSpec` has the mode read-write. A read-only transaction is a transaction call whose `TransactionSpec` has the mode read-only. The write connection is the one SQLite connection of a `SharedDb` that changes rows. The bridge thread is the thread named `sqlite-transaction-bridge`. A file database is a `SharedDb` that `SharedDb::new` opened. An in-memory database is a `SharedDb` that `SharedDb::open_in_memory_with_observability` opened. A reader worker is a thread of the reader pool (REQ-DBSQ-0026). The admission deadline is the longest time a read-write transaction waits for room in the channel of the bridge thread; it is 10 seconds. The run deadline of a read-write transaction is the longest time from its admission to its reply; it is 10 seconds. The run deadline of a read-only transaction is the reader request deadline (REQ-DBSQ-0026). A row operation is one call of a row method of the transaction handle. `StorageError` is the error type of `sc-storage`.

**MUST statements:**

- A `SharedDb` MUST start the bridge thread at its first transaction call that uses the write connection.
- The clones of one `SharedDb` MUST share one bridge thread.
- A read-write transaction MUST run on the write connection in one `BEGIN IMMEDIATE` transaction.
- A write request (REQ-DBSQ-0023) that arrives during a read-write transaction MUST commit after that transaction ends.
- A transaction call MUST return its reply after the commit of its SQLite transaction.
- A read-write transaction whose commit fails MUST return the `StorageError` with code `DBSQ.COMMIT`.
- A row operation that fails MUST leave the earlier row operations of its transaction in place, when SQLite kept the transaction open.
- A transaction that SQLite rolled back MUST answer each later row operation with the error that caused the rollback.
- A transaction call whose future is dropped before the native side starts its commit MUST roll back its row operations.
- A transaction call whose producer panics MUST roll back its row operations.
- A transaction call that reaches its run deadline MUST drop the producer's future.
- A transaction call that reaches its run deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- A read-write transaction that reaches the admission deadline MUST return the `StorageError` with code `DBSQ.QUEUE_FULL`.
- `retryable()` MUST be true on the `DBSQ.QUEUE_FULL` error.
- A read-only transaction on a file database MUST run in one SQLite transaction on the connection of one reader worker.
- A read-only transaction on a file database MUST read the same stored rows before and after another connection commits.
- A read-only transaction on an in-memory database MUST run on the write connection.
- A `SharedDb` MUST accept a write request after a transaction call ended by a drop, a panic or a deadline.

**MUST NOT statements:**

- A transaction call MUST NOT call its producer more than once.
- A `SharedDb` that has made no transaction call MUST NOT start the bridge thread.
- The bridge thread MUST NOT open a SQLite connection.

### Rationale

The producer stays on the caller's task, so it needs no `'static` bound (REQ-STO-0003), and a native thread runs each row operation on a connection that never crosses an `.await`. SQLite has one writer, so a transaction and the writer batches take turns on the write connection. SQLite reports no serialization failure, so the adapter has no retry. A file database in WAL mode gives a reader connection a stable snapshot. An in-memory database shares its cache between connections, so its read-only transactions take the write connection to keep theirs.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `transaction_admission_expiry_is_public_queue_full` of `src/writer/tests/contract.rs` holds the native writer lock behind an explicit gate, fills the real bridge channel after its receiver blocks, advances paused time to the admission deadline and asserts the public transaction returns retryable `DBSQ.QUEUE_FULL` without calling its producer.
- [ ] The test `bridge_is_lazy_shared_and_does_not_keep_its_owner_alive` of `src/async_impl/transaction/tests.rs` asserts no bridge before the first transaction call and after a plain write, and one bridge for a `SharedDb` and its clone.
- [ ] The test `write_submitted_during_transaction_commits_after_it_ends` of `src/async_impl/transaction/tests.rs` holds a read-write transaction open, asserts a write is pending, ends the transaction, and reads the written row.
- [ ] The test `deferred_outer_commit_failure_reaches_the_transaction_caller` of `src/async_impl/transaction/tests/edges.rs` asserts the code `DBSQ.COMMIT` and reads no row.
- [ ] The test `failed_savepoint_release_returns_public_commit` of `src/writer/tests/errors.rs` makes SQLite refuse the release of the writer's savepoint and asserts the code `DBSQ.COMMIT`.
- [ ] The test `duplicate_nullable_key_is_constraint_and_keeps_the_transaction_usable` of `src/async_impl/transaction/tests/edges.rs` fails one insert, reads the earlier row through the handle, and reads it again after the commit.
- [ ] The test `engine_rollback_refuses_later_writes_and_keeps_the_writer_usable` of `src/async_impl/transaction/tests/rollback.rs` asserts that a write after a SQLite rollback returns the text of the first error, and reads no row.
- [ ] The test `read_rollback_refuses_later_rows_and_preserves_the_public_cause` of `src/async_impl/transaction/tests/rollback.rs` makes a read inside a read-write transaction fail with an injected SQLite I/O error that rolls the transaction back, and asserts that a later write and a later read return the code, kind, message, recovery and source of that error, that `transaction` returns the same error, that no row is stored, and that a write after the transaction is stored.
- [ ] The test `native_actor_remembers_read_rollback_without_a_handle_check` of `src/async_impl/transaction/tests/rollback.rs` sends a write to the native thread after the same read rollback without the caller-side check and asserts that the native thread refuses it with the error of the read.
- [ ] The test `cancelling_a_producer_rolls_back_and_frees_the_writer` of `src/async_impl/transaction/tests.rs` drops a transaction future on a file database and on an in-memory database, then writes a row and reads only that row.
- [ ] The test `producer_panic_rolls_back_without_killing_the_native_writer` of `src/async_impl/transaction/tests/edges.rs` panics in the producer, then writes a row and reads only that row.
- [ ] The test `controlled_deadline_drops_the_producer_and_marks_retry_unsafe` of `src/async_impl/transaction/tests.rs` asserts the code `DBSQ.DEADLINE_EXCEEDED`, the kind `Timeout`, `retryable()` false and a dropped producer future.
- [ ] The test `read_only_deadline_drops_its_producer_and_releases_its_worker` of `src/async_impl/transaction/tests.rs` asserts the same for a read-only transaction on a file database and on an in-memory database.
- [ ] The test `a_second_producer_times_out_while_the_first_keeps_its_transaction` of `src/async_impl/transaction/tests.rs` asserts the kind `Timeout` for the second transaction and a commit of the first.
- [ ] The test `failed_begin_preserves_sqlite_kind_and_code` of `src/async_impl/tests.rs` holds the native write lock with a zero writer busy timeout and asserts `DBSQ.SQLITE`, kind `Timeout`, `retryable()` false and a source for the failed begin.
- [ ] The test `binary_conflict_identity_does_not_overwrite_a_nocase_key` of `src/async_impl/tests.rs` asserts `Constraint`, code `DBSQ.SQLITE` and `retryable()` false when a plain write stores no row, while preserving the existing row and rolling back the attempted insert audit.
- [ ] The test `closed_error_recovery_names_public_constructor` of `src/async_impl/transaction/tests.rs` closes the native command channel and asserts recovery text naming `SharedDb::new`.
- [ ] The test `native_retryability_follows_the_public_code` of `src/async_impl/transaction/tests.rs` asserts `retryable()` true for the queue-full error and false for the deadline and closed errors.
- [ ] The test `file_read_only_transaction_keeps_one_snapshot_while_writer_commits` of `src/async_impl/transaction/tests.rs` reads one row twice around a committed write and asserts equal values, with a pool of one reader worker and a plain read that stays pending.
- [ ] The test `memory_read_only_transaction_keeps_writes_in_the_writer_queue` of `src/async_impl/transaction/tests.rs` asserts that a write waits for the write connection while a read-only transaction is open.
- [ ] The suite function `transaction_value_error_and_borrowed_producer`, run by `tests/conformance.rs`, asserts that a producer that returns an error ran once.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0026: Reads run on a pool of reader workers

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A read request is one call of `read`, `read_all`, `read_where` or `count` of `Storage<T>` on a `SharedDb`. A reader worker is a thread that owns one SQLite read connection. The reader pool is the set of reader workers of one `SharedDb`. The reader request deadline is the longest time a read request waits in a queue and runs. A reader worker is quarantined when its statement is still running after the request deadline and a grace time. A file database is a `SharedDb` that `SharedDb::new` opened. An in-memory database is a `SharedDb` that `SharedDb::open_in_memory_with_observability` opened. `StorageError` is the error type of `sc-storage`.

**MUST statements:**

- A read request MUST run on a reader worker.
- The default size of the reader pool MUST be 8 reader workers.
- The default reader request deadline MUST be 10 seconds.
- The reader pool MUST run two read requests at the same time when two reader workers are free.
- A read request that finds no room in a queue of the reader pool MUST return an error without waiting.
- A read request that reaches the reader request deadline MUST return an error.
- The reader pool MUST interrupt a statement that is still running at the reader request deadline.
- The reader pool MUST replace a quarantined reader worker after its statement returns.
- A read request on an in-memory database MUST return the rows that committed write requests stored.
- The drop of the last owner of a reader pool MUST wait up to 5 seconds for its reader workers to exit.

**MUST NOT statements:**

- A read connection MUST NOT accept a statement that changes rows.

### Rationale

Reads do not wait behind the writer: SQLite in WAL mode serves readers while one connection writes. Bounded queues and a deadline keep a slow query from holding callers. An interrupted worker returns to service; a worker that does not return is replaced only after it gives up its connection, so the number of connections stays bounded.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `saturated_reader_pool_returns_public_retryable_queue_full` of `src/async_impl/tests/pool_contract.rs` gates the native worker and fills its bounded queue, then asserts a public read returns `DBSQ.QUEUE_FULL`, kind `Timeout`, and `retryable()` true.
- [ ] The test `expired_reader_request_returns_public_nonretryable_deadline` of `src/async_impl/tests/pool_contract.rs` holds the native worker and uses a zero caller budget as controlled input, then asserts a public read returns `DBSQ.DEADLINE_EXCEEDED`, kind `Timeout`, and `retryable()` false.
- [ ] The test `file_read_only_transaction_keeps_one_snapshot_while_writer_commits` of `src/async_impl/transaction/tests.rs` holds the only reader worker and asserts that `read_all` stays pending while a write completes.
- [ ] The test `connection_budget_fails_closed_and_names_each_contributor` of `src/reader_pool.rs` asserts `read_pool=8` for the default configuration.
- [ ] The test `shared_reader_default_deadline_is_config_owned` of `src/reader_pool.rs` asserts 10 seconds.
- [ ] The test `two_reader_workers_execute_independent_queries_in_parallel` of `src/reader_pool.rs` asserts that each of two requests observes the other in flight.
- [ ] The test `bounded_queue_expires_and_rejects_saturation_without_serializing_reads` of `src/reader_pool.rs` asserts the deadline error of a queued request and the saturation error of a request that found no room.
- [ ] The test `active_sqlite_statement_is_interrupted_and_worker_capacity_is_reclaimed` of `src/reader_pool.rs` asserts the deadline error, the SQLite interrupt result in the worker, and a later read on the same pool.
- [ ] The test `nonresponsive_worker_is_quarantined_then_replaced_only_after_returning` of `src/reader_pool.rs` passes.
- [ ] The test `shared_memory_reads_observe_committed_typed_writes` of `src/async_impl/tests.rs` writes a row to an in-memory database and reads it with `read_all`.
- [ ] The test `dropping_the_last_reader_pool_handle_joins_all_workers` of `src/reader_pool.rs` asserts that both workers exited when the drop returns.
- [ ] The test `defensive_reader_connection_rejects_writes` of `src/shared_db.rs` asserts that an insert on a read connection fails.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0027: The crate sets the SQLite connection settings

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A connection is a SQLite connection that a `SharedDb` opens. The write connection is the one connection of a `SharedDb` that changes rows. A read connection is a connection that a reader worker owns (REQ-DBSQ-0026). A file database is a `SharedDb` that `SharedDb::new` opened. The busy timeout is the time SQLite waits for a lock before it reports busy.

**MUST statements:**

- The crate MUST set the busy timeout of every connection to 2.5 seconds.
- The crate MUST set `foreign_keys = ON` on every connection.
- The crate MUST turn off double-quoted string literals in DML statements on every connection.
- The crate MUST turn off double-quoted string literals in DDL statements on every connection.
- The crate MUST set `journal_mode = WAL` on the write connection of a file database.
- A constructor MUST return an error when SQLite does not report the journal mode `wal` for a file database.
- The crate MUST open the read connections of a file database with the SQLite flag `SQLITE_OPEN_READ_ONLY`.
- The crate MUST set `query_only = ON` on every read connection.

**MUST NOT statements:**

- A public function of the crate MUST NOT take a busy timeout, a journal mode or a pragma value.

### Rationale

One place sets the settings, so every `SharedDb` behaves the same. The busy timeout is under the 3 second request budget of the copied machinery, and a compile-time assertion in `src/shared_db.rs` keeps it under. WAL lets readers run while the writer commits. With double-quoted string literals off, a quoted name that matches no column is an error and not a string.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `native_connections_use_2500_ms_busy_timeout_and_disable_both_dqs_settings` of `src/shared_db/tests/contract.rs` reads native busy timeout and both DQS configuration values on writer and reader connections for file and in-memory databases.
- [ ] The test `wal_startup_rejects_a_nonwal_mode_returned_by_sqlite` of `src/shared_db/tests/contract.rs` supplies a real memory connection in the file role, observes SQLite return the non-WAL mode `memory`, and asserts the startup helper rejects it.
- [ ] The test `deferred_outer_commit_failure_reaches_the_transaction_caller` of `src/async_impl/transaction/tests/edges.rs` fails a commit on a foreign key of the write connection.
- [ ] The test `file_read_only_transaction_keeps_one_snapshot_while_writer_commits` of `src/async_impl/transaction/tests.rs` commits a write while a read connection holds an open read transaction on the same file.
- [ ] The test `defensive_reader_connection_rejects_writes` of `src/shared_db.rs` asserts that an insert on a read connection fails.
- [ ] `src/lib.rs` exports no function but the items of REQ-DBSQ-0021, and neither constructor has a parameter for a setting.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0028: Failures are translated to StorageError with DBSQ codes

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `StorageError` is the error type of `sc-storage`; it has a code, a kind, `retryable()`, a recovery text and a source. `StorageErrorKind` is the enum of `sc-storage` for the kind. A DBSQ code is one of `DBSQ.OPEN`, `DBSQ.CHANNEL_CLOSED`, `DBSQ.QUEUE_FULL`, `DBSQ.DEADLINE_EXCEEDED`, `DBSQ.SQLITE` and `DBSQ.COMMIT`. A DBSQ error is a `StorageError` whose code is a DBSQ code. A boundary error is a DBSQ error that the function `storage_error` of `src/error.rs` builds. An internal error is the error value of the copied machinery that a boundary error wraps. A SQLite result is the result code that SQLite reports for a failed call.

**MUST statements:**

- The error type of every fallible public function of the crate MUST be `StorageError`.
- A constructor that fails MUST return the code `DBSQ.OPEN`.
- A read-write transaction whose `BEGIN IMMEDIATE` fails MUST return the code `DBSQ.SQLITE`.
- The kind of that failed-begin error MUST follow the SQLite result mapping in this record.
- A `Storage<T>::write` call or a write through a transaction handle that stores no row MUST return the code `DBSQ.SQLITE` with the kind `Constraint`.
- The recovery text of a `DBSQ.CHANNEL_CLOSED` error MUST name `SharedDb::new`.
- `retryable()` MUST be true on a DBSQ error with the code `DBSQ.QUEUE_FULL`.
- `retryable()` MUST be false on a DBSQ error with any other DBSQ code.
- The kind MUST be `Timeout` for the SQLite result `SQLITE_BUSY`.
- The kind MUST be `Timeout` for the SQLite result `SQLITE_LOCKED`.
- The kind MUST be `Unavailable` for the SQLite result `SQLITE_FULL`.
- The kind MUST be `Unavailable` for the SQLite result `SQLITE_READONLY`.
- The kind MUST be `Constraint` for the SQLite result `SQLITE_CONSTRAINT`.
- The kind MUST be `SchemaMismatch` for a read of a table that does not exist.
- The kind MUST be `SchemaMismatch` for a read of a column that the table lacks.
- The kind MUST be `SchemaMismatch` for a stored value that cannot be read as text.
- The code of a statement that SQLite refused for a constraint MUST be `DBSQ.SQLITE`.
- The display text of a `Storage<T>::write` that SQLite refused for a constraint MUST contain the text of the SQLite error.
- A boundary error MUST return its internal error from `std::error::Error::source`.

**MUST NOT statements:**

- The code of a boundary error MUST NOT contain `atm`, `daemon`, `mailbox` or `message` in any letter case.
- The words that the crate writes into the display text of a boundary error MUST NOT contain `atm`, `daemon`, `mailbox` or `message` in any letter case. The text of a SQLite error that the crate appends is not the crate's words.
- The recovery text of a boundary error MUST NOT contain `atm`, `daemon`, `mailbox` or `message` in any letter case.

### Rationale

The port fixes the kinds (REQ-STO-0004), and this record fixes which SQLite result gives which kind and which code. Only `DBSQ.QUEUE_FULL` states that the request was not accepted, so only it is safe to repeat. The copied machinery keeps its own error vocabulary; the boundary replaces its words in every text a caller reads, and keeps the original value as the source for diagnosis.

### Success Criteria

**Acceptance Criteria:**

- [ ] The test `failed_public_constructor_returns_open` of `src/shared_db/tests/contract.rs` passes a directory as the file path and asserts the public constructor returns `DBSQ.OPEN`, `retryable()` false and a source.
- [ ] The test `public_copied_errors_use_neutral_sqlite_contract` of `src/error.rs` asserts, for every internal code, carried kind and phase, a code that begins `DBSQ.`, `retryable()` true only for `DBSQ.QUEUE_FULL`, no banned word in the code, the display text and the recovery text, and the internal error as the source.
- [ ] The test `native_retryability_follows_the_public_code` of `src/async_impl/transaction/tests.rs` asserts the same retry rule for the errors of the transaction commands.
- [ ] The test `busy_and_locked_statement_errors_keep_their_existing_kinds` of `src/error.rs` asserts `Timeout` for `SQLITE_BUSY` and for `SQLITE_LOCKED`.
- [ ] The test `held_sqlite_write_lock_maps_to_timeout` of `src/async_impl/tests.rs` asserts `Timeout` for a write while another connection holds the write lock.
- [ ] The test `full_and_read_only_sqlite_errors_are_unavailable` of `src/error.rs` asserts `Unavailable` for `SQLITE_FULL` and for `SQLITE_READONLY`.
- [ ] The test `read_only_writer_maps_public_write_to_unavailable` of `src/async_impl/tests.rs` asserts `Unavailable` for a write on a query-only write connection.
- [ ] The test `native_unique_constraint_maps_to_constraint` of `src/async_impl/tests.rs` asserts `Constraint`.
- [ ] The test `unreadable_column_and_missing_table_are_schema_mismatch` of `src/async_impl/tests.rs` asserts `SchemaMismatch` for a text value that is not UTF-8 and for a dropped table.
- [ ] The test `missing_schema_is_schema_mismatch` of `tests/conformance.rs` runs the suite function of the same name for a missing column and a missing table.
- [ ] The test `constraint_failure_is_typed` of `tests/conformance.rs` passes the code `DBSQ.SQLITE` to the suite function of the same name.
- [ ] The test `constraint_failure_keeps_the_native_sqlite_text` of `tests/conformance.rs` asserts the code `DBSQ.SQLITE`, the kind `Constraint`, `retryable()` false, the SQLite error text in the display text and a source.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0029: What the crate does not provide

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: Production code is the Rust code under `crates/sc-runtime-db-sqlite/src` outside a `#[cfg(test)]` item and outside a file that only a `#[cfg(test)]` module includes. A public function is a function that another crate can call. A blocking item is a trait whose methods read or write stored rows without an async function, or an implementation of such a trait (REQ-STO-0005). A producer is the caller's function that returns the future of an `AtomicStorage::transaction` call.

**MUST NOT statements:**

- Production code MUST NOT contain a `CREATE TABLE` statement.
- Production code MUST NOT contain an `ALTER TABLE` statement.
- Production code MUST NOT store a schema version.
- The crate MUST NOT export a blocking item.
- A public function of the crate MUST NOT take SQL text as an argument.
- The crate MUST NOT run a producer again after a failure.

### Rationale

A consumer creates its own tables (REQ-STO-0002). The port records no blocking form of the transaction (REQ-STO-0003), and this crate ships no blocking item. SQL text stays inside the crate so that a consumer changes engine without changing its row code. This record repeats the adapter rules of REQ-STO-0002 for this crate because the copied machinery came from a project that owned its tables.

### Success Criteria

**Acceptance Criteria:**

- [ ] `rg -n -i 'register_schema|SchemaDriver|SchemaSpec|schema_version|CREATE TABLE|ALTER TABLE' crates/sc-runtime-db-sqlite/src` prints lines only in `test_rows.rs`, in the `tests` module of `shared_db.rs`, and in files named `tests.rs` or under a `tests/` folder.
- [ ] `rg -n 'BlockingStorage|feature = "blocking"' crates/sc-runtime-db-sqlite` prints nothing, and no public item of the crate reads or writes stored rows without an async function.
- [ ] `rg -n 'sql: (&str|String)' crates/sc-runtime-db-sqlite/src` prints no line of a public function: the variant `WriteOp::Raw` is behind `#[cfg(test)]`, the functions `execute_sql` and `SqliteWriterError::generated` are `pub(crate)`, and `raw` is a test helper.
- [ ] The suite function `transaction_value_error_and_borrowed_producer`, run by `tests/conformance.rs`, asserts that a producer that returns an error ran once.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## NFR-DBSQ-0001: SQLite write rate

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The reference is atm-core at commit `08db61f4`. The write benchmark is the storage benchmark of this repository in its single-write case: it takes the worker count, the write count per interval, the stop rule and the written values from the reference's admission-capacity harness for the target `sqlite`, and it submits each write through `Storage<T>::write` on a `SharedDb`. A run is one execution of the write benchmark against this crate and one against the reference, on the same host and the same file system. A write rate is the number of writes that returned `Ok` in a run, divided by the seconds of the run. A median is the median of the write rates of the six runs of one benchmark.

**MUST statements:**

- The median write rate of this crate in the write benchmark MUST be at least 46,000 writes per second.
- The median write rate of this crate in the write benchmark MUST be at least the median write rate of the reference in the same benchmark.
- Every write that returned `Ok` in a run MUST be stored in the database when the run ends.
- The write benchmark MUST fail when a write of this crate returns an error.

### Rationale

The design of this crate is copied from atm-core for its measured write rate (PRD-STO-3), so the copy must not be slower than the original on the same host. The owner set the absolute bar on 2026-12-04: 46,000 writes per second or better, with no error. A rate that counts a write the database does not hold would hide lost data, so each run compares the stored rows with the writes that returned `Ok`. Decided 2026-12-04 (bead run-7y72.sqlite.57): the workload, its parameters and its stop rule are those of the reference's own harness, unchanged; each side is called through its public write function.

### Success Criteria

**Acceptance Criteria:**

- [ ] The storage benchmark of bead run-7y72.sqlite.57, run on the controlled host, exits 0.
- [ ] Its report gives, for the single-write case, the six write rates and the median of each side, the stored-row count and the `Ok` count of each run, the error count of each run, both git commits and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
