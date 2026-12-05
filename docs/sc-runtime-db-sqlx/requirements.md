# sc-runtime-db-sqlx Requirements

**Status:** Active as of 2026-12-02; reconciled on 2026-12-04 to the adapter on the restarted wave (bead run-7y72.5). Decision: [ADR-RUN-0023](../architecture.md). Record number REQ-DBSX-0003 is not used: it described schema registration, which the adapters do not provide (REQ-STO-0002 in `docs/sc-storage/requirements.md`).

## REQ-DBSX-0001: One sqlx adapter crate with an engine per cargo feature

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The cargo tree of a crate is the output of `cargo tree -p <crate> -e normal --prefix none` with the named features. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. The Postgres adapter is the adapter of `sc-runtime-db-sqlx` for Postgres. The MySQL adapter is the adapter of `sc-runtime-db-sqlx` for MySQL.

**MUST statements:**

- `sc-runtime-db-sqlx` MUST provide its Postgres adapter under the cargo feature `postgres`.
- `sc-runtime-db-sqlx` MUST provide its MySQL adapter under the cargo feature `mysql`.
- The translation of a filter to SQL text MUST exist once in `sc-runtime-db-sqlx`.
- The implementation of `Storage<T>` for the two adapters MUST exist once in `sc-runtime-db-sqlx`.
- The Postgres adapter MUST build its SQL text in code that the MySQL adapter does not call.
- The MySQL adapter MUST build its SQL text in code that the Postgres adapter does not call.

**MUST NOT statements:**

- The cargo tree of `sc-runtime-db-sqlx` with any feature set MUST NOT list `sqlx-sqlite`.
- The cargo tree of `sc-runtime-db-sqlx` with any feature set MUST NOT list `libsqlite3-sys`.

### Rationale

Postgres and MySQL are where sqlx is used (PRD-STO-2). One crate with a feature per engine replaces two generated crates that repeat each other. An application that also uses SQLite links one SQLite client library.

A unique index of Postgres or MySQL does not treat two null values as equal, so the upsert statement of either engine would store a second row for a key that holds a null value (REQ-STO-0001 requires replacement). For such a key, and only for such a key, both adapters delete the rows that match the key with the engine's null-safe comparison and then insert, inside a serializable transaction and a savepoint; a row whose key holds no null value is written with the same single statement as before. As in the SQLite adapter, a replacement by delete and insert fires the table's delete triggers and foreign-key actions (lead decision 2026-12-04, bead run-7y72.sqlx.18). Decided 2026-12-04 (bead run-7y72.sqlx.20): the MySQL errors 1205 (lock wait timeout), 1206 (lock table full) and 1213 (deadlock) end the transaction for the adapter. The server rolls the whole transaction back on 1206 and 1213 always and on 1205 when `innodb_rollback_on_timeout` is on, and the error does not say which. A producer that hides such an error therefore cannot commit part of its work (REQ-STO-0003). The cost: with `innodb_rollback_on_timeout` off, a caller cannot continue the same transaction after a lock wait timeout and runs the transaction again.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0.
- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0.
- [ ] The cargo tree with `--all-features` contains neither `sqlx-sqlite` nor `libsqlite3-sys`.
- [ ] A unit test per engine builds the SQL text of a write of one row type and asserts that engine's placeholder and identifier-quote characters.
- [ ] The tests `writing_a_null_key_twice_replaces_the_row` and `null_key_insert_refuses_existing_row` of `tests/postgres.rs` and `tests/mysql.rs` run the `sc-storage` conformance functions `nullable_key_write_replaces` and `nullable_key_insert_refuses_duplicate` on a live server and assert one stored row.
- [ ] The test `concurrent_null_key_writes_are_serialized` of `tests/postgres.rs` and `tests/mysql.rs` holds two writers of the same null key after their delete and before their insert with a lock that the test controls, releases them, and asserts one stored row.
- [ ] The test `killed_null_writer_rolls_back_delete` of `tests/postgres.rs` and `tests/mysql.rs` ends the session of a writer that is held after its delete and asserts a typed error and the earlier row.
- [ ] The test `failed_null_key_write_preserves_prior_row_when_error_is_swallowed` of `tests/mysql.rs` makes the insert of a null-key write fail inside a caller's transaction, lets the producer return success, and asserts the earlier row.
- [ ] The test `rejected_write_does_not_leave_a_committed_row` of `tests/mysql.rs` writes a row whose stored value differs from the value sent, asserts the typed error of the write and asserts that a later read finds no such row.
- [ ] The test `swallowed_verification_failure_does_not_commit_the_write` of `tests/mysql.rs` makes the same write fail inside a caller's transaction, lets the producer return `Ok` and asserts that the committed transaction did not store the row.
- [ ] The test `cancelling_standalone_write_releases_its_transaction` of `tests/mysql.rs` drops a standalone write that is held by the server and asserts that the row is absent and that the next write on the pool succeeds.
- [ ] The test `standalone_write_keeps_verification_on_the_transaction_connection` of `src/mysql.rs` asserts that the standalone MySQL write begins a transaction, runs the write and its verification read on that transaction's connection, and commits after them. No test drives a second session between the write and the read.
- [ ] The test `swallowed_lock_timeout_cannot_commit_after_engine_rollback` of `tests/mysql.rs` holds a row lock in a second session, lets a write of the transaction end with MySQL error 1205, lets the producer return `Ok`, and asserts that the transaction returns the error and stores no row. It sets the global `innodb_lock_wait_timeout` to 1 and restores the earlier value.
- [ ] The test `mysql_transaction_abort_numbers_are_classified` of `src/mysql.rs` asserts that 1205, 1206 and 1213 end the transaction and that 1048, 1062 and 1364 do not. No test produces 1206 on a server.
- [ ] The test `swallowed_deadlock_does_not_report_a_commit` of `tests/mysql.rs` against a real MySQL server makes two transactions deadlock on two rows, checks that the victim's error has the native number 1213, lets the victim's producer return `Ok`, and asserts that the victim's transaction returns an error, that the victim's row is not stored and that the other transaction's row is stored.
- [ ] A unit test per engine asserts the whole SQL text of a write and of an insert of a row whose key holds no null value.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0301

## REQ-DBSX-0002: The sqlx adapter uses a connection pool

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The pool is the `sqlx` connection pool of one database. An operation is a `Storage<T>` call or an `AtomicStorage::transaction` call. A serialization failure is the engine's report that a transaction must be run again. The serializable isolation level is the SQL isolation level `SERIALIZABLE`. `StorageError` is the error type of `sc-storage`. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write. The pool deadline is the longest time an operation waits for a pool connection.

**MUST statements:**

- Every operation of `sc-runtime-db-sqlx` MUST run on a connection taken from the pool.
- The pool deadline MUST have a finite default.
- A read-write transaction of `sc-runtime-db-sqlx` MUST run at the serializable isolation level.
- The number of retries after a serialization failure MUST have a finite default.
- A transaction that fails for a serialization failure after its last retry MUST return a `StorageError` of the kind `Conflict`.
- An operation whose wait for a pool connection reaches the pool deadline MUST return a `StorageError`.
- `retryable()` MUST be true on the `StorageError` of an operation that reached the pool deadline.

### Rationale

Postgres and MySQL run concurrent writers in the server, so a pool is the direct design. Serializable isolation keeps a check-then-insert transaction correct under concurrent writers. A writer channel is added only if a campaign measures it faster.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test holds every pool connection and asserts the deadline error and its retry flag.
- [ ] A test reads the isolation level inside a read-write transaction on each engine.
- [ ] The campaign of NFR-DBSX-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSX-0004: The Postgres adapter type and its open options

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. The Postgres adapter is the adapter of `sc-runtime-db-sqlx` for Postgres. The pool is the `sqlx` connection pool of one database. An operation is a `Storage<T>` call or an `AtomicStorage::transaction` call. The pool deadline is the longest time an operation waits for a pool connection. `PostgresDatabase::open` is the async function of `sc-runtime-db-sqlx` that opens the Postgres adapter. `PostgresOpenOptions` is the type of `sc-runtime-db-sqlx` that carries the limits that `PostgresDatabase::open` applies.

**MUST statements:**

- The Postgres adapter MUST be the type `PostgresDatabase`.
- `PostgresDatabase::open` MUST take a `PostgresOpenOptions`.
- `PostgresOpenOptions` MUST let the caller set the pool deadline.
- `PostgresOpenOptions` MUST have the public field `max_connections`, the largest number of connections in the pool.
- The default of `max_connections` MUST be 5.
- `PostgresOpenOptions` MUST have the public field `serialization_retries`, the number of times the adapter runs a read-write transaction again after the engine reports a serialization conflict.
- The default of `serialization_retries` MUST be 3.

### Rationale

The owner decided that each adapter names its handle after its engine: the SQLite adapter has `SqliteDatabase`, and the Postgres adapter has `PostgresDatabase`, `PostgresDatabase::open` and `PostgresOpenOptions`. `PostgresOpenOptions` carries the pool deadline of REQ-DBSX-0002. The adapter on the restarted wave also carries the pool size and the retry count of REQ-DBSX-0002 as public fields with defaults; the wave-1 review found that no record named them (bead run-7y72.sqlx.9), and this record names them.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0 with a test that calls `PostgresDatabase::open` with a `PostgresOpenOptions`.
- [ ] A unit test builds a `PostgresOpenOptions` with a set pool deadline and reads that pool deadline back.
- [ ] A unit test reads 5 and 3 from the fields `max_connections` and `serialization_retries` of the default `PostgresOpenOptions`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSX-0005: The MySQL adapter type and its open options

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. The MySQL adapter is the adapter of `sc-runtime-db-sqlx` for MySQL. The pool is the `sqlx` connection pool of one database. An operation is a `Storage<T>` call or an `AtomicStorage::transaction` call. The pool deadline is the longest time an operation waits for a pool connection. `MySqlDatabase::open` is the async function of `sc-runtime-db-sqlx` that opens the MySQL adapter. `MySqlOpenOptions` is the type of `sc-runtime-db-sqlx` that carries the limits that `MySqlDatabase::open` applies.

**MUST statements:**

- The MySQL adapter MUST be the type `MySqlDatabase`.
- `MySqlDatabase::open` MUST take a `MySqlOpenOptions`.
- `MySqlOpenOptions` MUST let the caller set the pool deadline.
- `MySqlOpenOptions` MUST have the public field `max_connections`, the largest number of connections in the pool.
- The default of `max_connections` MUST be 5.
- `MySqlOpenOptions` MUST have the public field `serialization_retries`, the number of times the adapter runs a read-write transaction again after the engine reports a serialization conflict.
- The default of `serialization_retries` MUST be 3.

### Rationale

The owner decided that each adapter names its handle after its engine: the MySQL adapter has `MySqlDatabase`, `MySqlDatabase::open` and `MySqlOpenOptions`, with MySQL spelled `MySql` as `sqlx` spells it. `MySqlOpenOptions` carries the pool deadline of REQ-DBSX-0002. The adapter on the restarted wave also carries the pool size and the retry count of REQ-DBSX-0002 as public fields with defaults; the wave-1 review found that no record named them (bead run-7y72.sqlx.9), and this record names them.

The MySQL adapter compares text by its bytes on a column of any collation. For an equality on a text column, in a key and in a filter, it emits the plain comparison before the byte comparison, so that MySQL can use an index on the column; the byte comparison then rejects a row that is equal only under the collation (bead run-7y72.w1.11, measured with `EXPLAIN` on MySQL 8.4). A filter with `In`, a range or an order on a text column compares by bytes only and does not use an index of a case-insensitive collation; a consumer that needs an index there declares the column with a binary collation.

### Success Criteria

**Acceptance Criteria:**

- [ ] The tests `emitted_key_and_filter_equality_use_the_name_index` and `emitted_equality_uses_case_insensitive_index_with_exact_guard` of `src/mysql/filter_tests.rs` run against a real MySQL server, read the plan of the emitted statements on a 1,024-row indexed table and assert an index lookup for the read, the filter and the delete and a full scan for the byte comparison alone; the second holds `value` and `VALUE` under `utf8mb4_0900_ai_ci` and asserts that only `value` is returned.
- [ ] The test `equality_prefilter_preserves_binary_matches_and_composite_key_bindings` of `tests/mysql.rs` reads, filters and deletes by a two-column text key and asserts that rows differing by case or by a trailing space are kept apart.
- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0 with a test that calls `MySqlDatabase::open` with a `MySqlOpenOptions`.
- [ ] A unit test builds a `MySqlOpenOptions` with a set pool deadline and reads that pool deadline back.
- [ ] A unit test reads 5 and 3 from the fields `max_connections` and `serialization_retries` of the default `MySqlOpenOptions`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## NFR-DBSX-0001: The sqlx adapter is no slower than the generated stores it replaces

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The admission workload is the worker count and the admission count of atm-core's `scripts/smoke/run_admission_capacity.py`. The controlled host is the benchmark host of ADR-RUN-0015. The old store is the generated `store-postgres` or `store-mysql` crate at the commit before `sc-runtime-db-sqlx` replaces it. A campaign is one run of the admission workload against the old store and against `sc-runtime-db-sqlx` for one engine on the controlled host. A p50 value is the median of the per-run values that the harness reports.

**MUST statements:**

- In a Postgres campaign, the p50 writes per second of `sc-runtime-db-sqlx` MUST be at least the p50 writes per second of the old store.
- In a MySQL campaign, the p50 writes per second of `sc-runtime-db-sqlx` MUST be at least the p50 writes per second of the old store.
- The campaign report MUST be committed under `site/reports/benchmark-storage/`.

### Rationale

atm-core has no Postgres or MySQL measurement to match. The existing generated store is the only measured reference, and the move must not lose performance.

### Success Criteria

**Acceptance Criteria:**

- [ ] A storage campaign of the benchmark harness under `scripts/benchmark` exits 0 on the controlled host. No storage campaign exists at 2026-12-04.
- [ ] The committed campaign JSON records both p50 values per engine, the git SHA and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0015
