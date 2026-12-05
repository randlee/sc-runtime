# sc-storage Requirements

**Status:** Active as of 2026-12-02; reconciled on 2026-12-04 to the port that the restarted wave copied (bead run-7y72.5). Decision: [ADR-RUN-0023](../architecture.md). Record numbers REQ-STO-0007 to REQ-STO-0011 are not used: they described schema registration, which this crate does not provide (REQ-STO-0002).

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. A key is the ordered list of the values of a row's key columns; its Rust type is `&[StorageValue]`, a slice of values of the enum `StorageValue` (REQ-STO-0012). A statement about a signature is verified by reading `crates/sc-storage/src/lib.rs`; a statement about what a method returns is verified by a unit test. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `StorageError` is the error type of `sc-storage`. A row description is what a row type states through `StorageRow`: its table, its columns and its key columns. A row description is valid when it names at least one key column, names no column twice, and names every key column among its columns.

**MUST statements:**

- The `sc-storage` crate MUST export the async trait `Storage<T>`.
- `Storage<T>::read` MUST return the stored row of type `T` that has the given key.
- `Storage<T>::read` MUST return `None` when no stored row has the given key.
- `Storage<T>::read_all` MUST return every stored row of type `T`.
- `Storage<T>::write` MUST store one row of type `T`.
- `Storage<T>::write` MUST replace the stored row that has the same key.
- The error type of every method of `Storage<T>` MUST be `StorageError`.
- A call whose key holds another number of values than the row type has key columns MUST return the `StorageError` with code `STO.KEY_MISMATCH`.
- A call for a row type whose row description is not valid MUST return the `StorageError` with code `STO.INVALID_ROW_TYPE`.
- The kind of the `STO.KEY_MISMATCH` error MUST be `Other`.
- The kind of the `STO.INVALID_ROW_TYPE` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.KEY_MISMATCH` error.
- `retryable()` MUST be false on the `STO.INVALID_ROW_TYPE` error.

**MUST NOT statements:**

- A public function of `sc-storage` outside its cargo feature `conformance` MUST NOT panic.
- A function of the conformance suite MUST NOT panic for any reason but a failed assertion of the suite.

### Rationale

PRD-STO-1 states the contract: `Storage<T>` reads and writes `T`. PRD-ENG-8 requires typed results and no panic on a public path. Replacement on the same key keeps the rule of ADR-RUN-0307. The owner decided on 2026-12-02 (issue randlee/sc-runtime#240) that a key is an ordered list of columns. A further item of the port is added by amending these records.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test passes a key of one value for a row type with two key columns and asserts the code `STO.KEY_MISMATCH`, the kind `Other` and `retryable()` false.
- [ ] A unit test defines a row type whose key column is not among its columns and asserts the code `STO.INVALID_ROW_TYPE`, the kind `Other` and `retryable()` false.
- [ ] `crates/sc-storage/src/lib.rs` exports `Storage<T>` with `read`, `read_all` and `write`.
- [ ] A unit test per adapter writes a row, reads it by key, reads a missing key, writes the same key again and reads all rows.
- [ ] The same unit test passes per adapter for a row type whose key has two columns, and a row that differs in one key column is a second stored row.
- [ ] The conformance functions `nullable_key_write_replaces` and `nullable_key_insert_refuses_duplicate` of `src/async_impl/conformance.rs` write a row whose key value is null twice and assert one stored row with the second payload, and insert a row with a stored null key and assert the kind `Constraint` and the first row; every adapter runs both.
- [ ] The test `composite_nullable_key_preserves_full_identity` of `sc-runtime-db-sqlx` against a real PostgreSQL server and a real MySQL server, and the test `nullable_composite_keys_replace_and_delete_the_full_identity` of `sc-runtime-db-sqlite`, use a two-column key whose first value is null and assert that a second `write` of the same key replaces one row, that `read` returns it, that `delete` returns true and then false, and that the row whose key differs in the second column is unchanged; the `sc-runtime-db-sqlx` test also asserts that a second `insert` of the same key returns the kind `Constraint` and leaves the first row.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0307

## REQ-STO-0002: A row type describes its own table

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. An adapter crate is `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx`. A consumer is a crate that defines a row type. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A column value is a value of the enum `StorageValue` (REQ-STO-0012). A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`.

**MUST statements:**

- A row type MUST name its table through `StorageRow`.
- A row type MUST name its key columns through `StorageRow`.
- A row type MUST name the order of its key columns through `StorageRow`.
- A row type MUST name at least one key column.
- A row type MUST list its columns through `StorageRow`.
- A row type MUST encode itself to column values through `StorageRow`.
- A row type MUST decode itself from column values through `StorageRow`.
- The `sc-storage` crate MUST export the function `row_description`, which returns the `RowDescription` of a row type.
- The `sc-storage` crate MUST export the function `encode_row`, which returns the column values of one row in the order of the row type's columns.
- `encode_row` MUST return the `StorageError` with code `STO.INVALID_VALUE` for a row that encodes another number of values than the row type has columns.
- `StorageError` MUST provide the associated function `invalid_value`, which returns an error with code `STO.INVALID_VALUE`, kind `Other` and `retryable()` false.
- `sc-runtime-db-sqlx` MUST build its row descriptions with `row_description`.
- `sc-runtime-db-sqlx` MUST encode the rows it writes with `encode_row`.
- `sc-runtime-db-sqlite` MUST encode the rows that `Storage<T>::write` stores with `encode_row`.
- An adapter crate MUST NOT construct the `STO.INVALID_VALUE` error outside its tests except through `StorageError::invalid_value`.
- An adapter crate MUST quote every table name that it places in SQL.
- An adapter crate MUST quote every column name that it places in SQL.
- An adapter crate MUST pass every column value as a parameter of the SQL statement.

**MUST NOT statements:**

- A method of `Storage<T>` MUST NOT take SQL text as an argument.
- `sc-storage` MUST NOT define a row type outside items behind its cargo feature `conformance`.
- An adapter crate MUST NOT define a row type outside its tests.
- `sc-storage` MUST NOT create a consumer's table.
- `sc-storage` MUST NOT alter a consumer's table.
- `sc-storage` MUST NOT store a version of a consumer's schema.
- An adapter crate MUST NOT create a consumer's table.
- An adapter crate MUST NOT alter a consumer's table.
- An adapter crate MUST NOT store a version of a consumer's schema.

### Rationale

Consumer tables stay out of the engines, so one engine serves every consumer and a consumer changes engine without changing its row code (PRD-STO-2, PRD-STO-5). A consumer's table is created by the consumer's own create statements, which the consumer runs before its first row operation. The owner ruled on 2026-12-03 that the port is copied from the working implementation and that an addition lands only with proof; the copied port creates no table, stores no schema version and runs no migration, and no 0.5.0 consumer needs it to, so this record blocks it. The conformance suite of REQ-STO-0006 needs row types of its own, so the rule for `sc-storage` leaves out the items behind its cargo feature `conformance`. The consumer's create statements must declare the key columns as the primary key or as a unique key, because `write` replaces by key; an adapter does not check it. Decided 2026-12-04 (bead run-7y72.sto.12, a finding of the frozen-wave review): the row description, the row encoding and the invalid-value error were written three times, in `sc-storage` and in both adapters, with three recovery texts; they exist once in `sc-storage`, and `sc-runtime-db-sqlx` uses them. The same code of `sc-runtime-db-sqlite` was found to be written in this repository and not copied from atm-core, so it uses the shared row encoding and error as well, and keeps only its own row type for building SQL (bead run-7y72.sqlite.56).

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` exports `StorageRow` with the table, key columns, columns, encode and decode items.
- [ ] `crates/sc-storage/src/lib.rs` exports `row_description` and `encode_row`, and `rg -n 'fn desc|fn encode<|fn invalid\(' crates/sc-runtime-db-sqlx/src` prints no line.
- [ ] `rg -n '"STO.INVALID_VALUE"' crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints no line outside a test module.
- [ ] The test `invalid_storage_inputs_are_validated_before_pool_acquisition` of `sc-runtime-db-sqlx` against a real PostgreSQL server and a real MySQL server writes a row that encodes no value for its one column and asserts the code `STO.INVALID_VALUE` and the kind `Other`.
- [ ] `rg 'impl StorageRow for' crates/sc-storage/src crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints no line outside a `#[cfg(test)]` module and outside an item behind the cargo feature `conformance` of `sc-storage`.
- [ ] A unit test per adapter stores a row whose text value contains a quote character and reads the same value back.
- [ ] `rg -i 'register_schema|SchemaDriver|SchemaSpec|schema_version|CREATE TABLE|ALTER TABLE' crates/sc-storage/src crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints no line outside a `#[cfg(test)]` module and outside an item behind the cargo feature `conformance` of `sc-storage`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-STO-0003: Several row operations run as one atomic transaction

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A producer is the caller's function that returns the future of one transaction run. A transaction handle is the value the adapter passes to the producer. A statement about what `transaction` does is verified by a unit test. `TransactionSpec` is the struct of `sc-storage` that a caller passes to `AtomicStorage::transaction`. A row type is a Rust type that implements `StorageRow`. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A row operation is one call of a row method of the transaction handle. A producer run is one call of the producer together with the future that the call returns. `R` is the type of the value that a successful producer run returns. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). A column value is a value of the enum `StorageValue` (REQ-STO-0012). `Transaction` is the struct of `sc-storage` that is the transaction handle of every adapter. It privately holds a `&mut dyn TransactionDriver` and a `TransactionMode`, and an adapter builds it with `Transaction::new(driver, mode)`. `&mut Transaction` is an exclusive reference to a `Transaction`. The row methods of `Transaction` are five async functions, each generic over a row type `T` and with the error type `StorageError`: `read` takes a key as `&[StorageValue]` and gives `Option<T>`; `write` and `insert` take `&T` and give `()`; `read_where` takes `&Filter`, `&Order` and a `NonZeroU32` limit and gives `Vec<T>`; `count` takes `&Filter` and gives `u64`. `TransactionDriver` is the trait of `sc-storage` for the adapter's side of one open transaction; it requires `Send`. It has six methods: the five row-operation methods of the same names and `transaction_aborted`, which takes `&StorageError` and reports whether the database aborted the transaction. Each row-operation method takes `&mut self` and a `RowDescription`, takes an owned `Vec<StorageValue>` where the row method takes `&T`, gives `Vec<StorageValue>` where the row method gives `T`, and returns a `TransactionFuture`. `RowDescription` is the struct of `sc-storage` (`Clone`, `Copy`, `Debug`) that holds a row description (REQ-STO-0001) in three public fields: `table` of type `&'static str`, and `columns` and `key_columns` of type `&'static [&'static str]`. `TransactionFuture<'a, R>` is the alias of `sc-storage` for `Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>`: a boxed `Send` future that may borrow for the lifetime `'a`. `for<'a> FnMut(&'a mut Transaction<'_>) -> Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>` is the Rust bound of a function that can be called more than once, takes a `&mut Transaction`, and returns a `TransactionFuture<'a, R>`. `TransactionMode` is the enum of `sc-storage` (`Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`) for the mode of a transaction: `ReadOnly` is the mode read-only and `ReadWrite` is the mode read-write. A read-only transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-only. `TransactionSpec` (`Clone`, `Debug`) is built with `TransactionSpec::new(name, mode)` from a name that converts into a `String`; `name()` gives the name as `&str` and `mode()` gives the `TransactionMode`. A retry is a further producer run that an adapter starts inside one `AtomicStorage::transaction` call. `STO.READ_ONLY_TRANSACTION` is a code of `StorageError`. A transaction commits when the adapter makes the row operations of its producer run permanent in the database. The stored rows are the rows that the database holds. Transactions run one at a time when each one starts after the one before it has committed. A `'static` producer is a producer whose type meets the Rust bound `'static`.

**MUST statements:**

- `AtomicStorage::transaction(spec, producer)` MUST commit every row operation of one producer run together.
- `AtomicStorage::transaction(spec, producer)` MUST discard every row operation of a producer run that returns an error.
- The read-write transactions that commit MUST leave the stored rows that running them one at a time, in some order, leaves.
- The transaction handle MUST provide `read` for any row type.
- The transaction handle MUST provide `write` for any row type.
- The transaction handle MUST provide `insert` for any row type.
- An adapter MUST call the producer again to start each retry.
- `TransactionSpec` MUST carry the name of the transaction.
- `TransactionSpec` MUST carry the mode of the transaction, read-only or read-write.
- `TransactionSpec` MUST be marked `#[non_exhaustive]`.
- `sc-storage` MUST define the struct `Transaction` as the transaction handle.
- An adapter MUST pass the transaction handle to the producer as `&mut Transaction`.
- `AtomicStorage::transaction` MUST accept as its producer any `Send` value of `for<'a> FnMut(&'a mut Transaction<'_>) -> Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>`.
- The future that `AtomicStorage::transaction` returns MUST be `Send`.
- The output of the future that `AtomicStorage::transaction` returns MUST be `Result<R, StorageError>`.
- `AtomicStorage::transaction` MUST return the value of the producer run that it committed.
- `AtomicStorage::transaction` MUST take its `TransactionSpec` by shared reference.
- `sc-storage` MUST define the enum `TransactionMode`.
- `TransactionMode` MUST have the variant `ReadOnly`.
- `TransactionMode` MUST have the variant `ReadWrite`.
- `TransactionSpec` MUST have no public field.
- `sc-storage` MUST define the trait `TransactionDriver`.
- Each method of `TransactionDriver` MUST run one row operation on column values.
- An adapter MUST implement `TransactionDriver` for its open transaction.
- Every row method of `Transaction` MUST take `&mut self`.
- A call of `write` through the handle of a read-only transaction MUST return the `StorageError` with code `STO.READ_ONLY_TRANSACTION`.
- A call of `insert` through the handle of a read-only transaction MUST return the `StorageError` with code `STO.READ_ONLY_TRANSACTION`.
- The kind of the `STO.READ_ONLY_TRANSACTION` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.READ_ONLY_TRANSACTION` error.
- A transaction whose producer run started a `write` or an `insert` through the handle and returned before that call completed MUST return the `StorageError` with code `STO.INCOMPLETE_OPERATION`, unless an earlier error aborted the transaction.
- A transaction that returns the code `STO.INCOMPLETE_OPERATION` MUST NOT change the stored rows.
- The kind of the `STO.INCOMPLETE_OPERATION` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.INCOMPLETE_OPERATION` error.
- A `read`, `read_where` or `count` through the handle that the producer run started and did not complete MUST NOT by itself make the transaction fail.
- An adapter MUST start a retry only for a producer run or commit that returned the kind `Conflict`.

**MUST NOT statements:**

- `AtomicStorage::transaction` MUST NOT require a `'static` producer.
- The transaction handle MUST NOT provide `delete`.
- `Transaction` MUST NOT call its `TransactionDriver` for a call that returns the code `STO.READ_ONLY_TRANSACTION`.

### Rationale

PRD-STO-6 requires several row operations as one atomic unit, and PRD-STO-7 prefers a transaction future. A fresh future per retry and a non-exhaustive spec leave room for a transaction's own retry logic (PRD-STO-8). The owner approved the transaction handle's type and the bound on the producer on 2026-12-03, and this record holds them; a blocking form of `AtomicStorage` is not recorded. Decided 2026-12-04 (bead run-7y72.sqlx.22, a run-qa finding): a producer that drops a write and returns `Ok` would commit a part of an adapter's multi-statement write, so an incomplete `write` or `insert` fails the transaction; an abandoned read changes no stored row and stays the caller's choice. The handle is one concrete struct because a stored producer must name its handle type. Row typing and the read-only refusal live once in `Transaction`, and an adapter implements five operations on column values. Amended 2026-12-03 by owner ruling 2026-12-03 (bead run-7y72.w2.23): no 0.5.0 consumer; the transaction handle has no `delete`, and `Storage<T>::delete` of REQ-STO-0012 stays. The handle is lent by reference, so no row operation can follow the end of a producer run. A producer's future cannot borrow the caller's local variables; each run clones or shares its inputs. The producer's error type is `StorageError`, so a producer reports a refusal of its own domain as a successful value. `TransactionSpec` and `TransactionMode` are outside the async and blocking folders so that a later blocking form can use them; `TransactionMode` is not marked `#[non_exhaustive]`. Without the read-only rule a write in a read-only transaction would succeed on a `:memory:` SQLite database.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter runs a transaction that writes two row types and then fails, and reads neither row afterwards.
- [ ] A unit test per adapter runs a transaction that writes two row types and succeeds, and reads both rows afterwards.
- [ ] A unit test per adapter runs a transaction that inserts a row and reads it, each through the transaction handle.
- [ ] A test on each server engine runs two producers: the first reads key A and key B and inserts A when B is absent, the second reads both and inserts B when A is absent; each producer signals after its reads and waits for the other's signal before its insert on its first run; the test reads exactly one of A and B after both end.
- [ ] On SQLite the first producer signals after its reads and waits for a signal from the test; the second producer is started after that signal with a deadline that the test shortens and returns the kind `Timeout`; the test then releases the first producer and reads A and not B after it commits.
- [ ] `crates/sc-storage/src/lib.rs` exports `TransactionSpec`, and the declaration of `TransactionSpec` is marked `#[non_exhaustive]`.
- [ ] A unit test of `sc-storage` calls each of `write` and `insert` through a `Transaction` of the mode `ReadOnly` over a test `TransactionDriver` that counts its calls, and asserts for each the code `STO.READ_ONLY_TRANSACTION`, the kind `Other`, `retryable()` false and a count of zero.
- [ ] A unit test per adapter calls each of `write` and `insert` through the handle of a read-only transaction and asserts the code `STO.READ_ONLY_TRANSACTION`.
- [ ] The unit tests `dropped_mutations_stay_incomplete_after_a_completed_write`, `completed_write_and_dropped_read_do_not_fail_finish` and `earlier_abort_error_has_priority_over_an_incomplete_write` of `crates/sc-storage/src/async_impl/transaction.rs` assert the code `STO.INCOMPLETE_OPERATION`, its kind, `retryable()` false and its recovery text for a dropped `write` and a dropped `insert` that a completed `write` follows, `Ok` after a dropped `read`, and the earlier abort error when both apply.
- [ ] The tests `dropped_null_key_write_fails_and_rolls_back` and `dropped_null_key_write_stays_failed_after_later_write` of `sc-runtime-db-sqlx` against a real PostgreSQL server and a real MySQL server, and `dropped_nonnull_replace_fails_and_rolls_back` and `dropped_nonnull_replace_stays_failed_after_later_write` against a real MySQL server, drop a `write` that a trigger holds on the server, let the producer return `Ok`, and assert the code `STO.INCOMPLETE_OPERATION`, the earlier stored row and a successful next transaction on the same pool connection.
- [ ] The test `dropped_mutation_is_sticky_and_native_bridge_rolls_back` of `sc-runtime-db-sqlite` asserts the same for the SQLite adapter.
- [ ] A unit test per adapter runs a transaction whose producer returns a value and asserts that `AtomicStorage::transaction` returns that value.
- [ ] A unit test per adapter runs a transaction whose producer returns a `StorageError` of the kind `Other` and asserts that the producer ran once.
- [ ] A test per adapter passes the future that `AtomicStorage::transaction` returns to a function that accepts only a `Send` value, and compiles.
- [ ] A test passes `AtomicStorage::transaction` a producer closure that captures a reference to a local variable of the test function and gives the future of each run its own clone of that variable, and compiles.
- [ ] `sc-storage` exports `Transaction`, `TransactionDriver` and `TransactionMode`, and `TransactionMode` has the variants `ReadOnly` and `ReadWrite`.
- [ ] The declaration of `TransactionSpec` has no field marked `pub`, and each row method of `Transaction` declares `&mut self`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-STO-0004: Storage failures are StorageError values

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A stable code is a string that keeps its value across releases of `sc-storage`. `StorageErrorKind` is the enum of `sc-storage` that classifies a `StorageError` in the same way on every engine. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. A serialization failure is the engine's report that a transaction must be run again.

**MUST statements:**

- `StorageError` MUST return a `StorageErrorKind` from `kind()`.
- `StorageErrorKind` MUST be marked `#[non_exhaustive]`.
- An adapter MUST return the kind `Constraint` for a write that the engine refused for a constraint.
- An adapter MUST return the kind `Timeout` for an operation that ended at a deadline.
- An adapter MUST return the kind `Closed` for an operation on storage that has shut down.
- An adapter MUST return the kind `Conflict` for a transaction that the engine ended for a serialization failure.
- An adapter MUST return the kind `SchemaMismatch` when the table lacks a column of the row type.
- An adapter MUST return the kind `SchemaMismatch` when the table of the row type does not exist.
- An adapter MUST return the kind `SchemaMismatch` when a stored value cannot be read as the type of its column.
- An adapter MUST return the kind `Unavailable` when the database refuses the operation because its storage is full or read-only.
- An adapter MUST return the kind `Other` for a failure that fits none of the kinds `Constraint`, `Timeout`, `Unavailable`, `Closed`, `Conflict` and `SchemaMismatch`.
- `StorageError` MUST return a stable code from `code()`.
- `StorageError` MUST state from `retryable()` whether repeating the call is safe.
- `StorageError` MUST return the caller's next step from `recovery()`.
- `StorageError` MUST return the engine's error from `std::error::Error::source` when the engine produced one.

### Rationale

A caller decides on the kind, the code and the retry flag without reading message text (PRD-ENG-8, ADR-RUN-0006). The kind is the same on every engine; a code may name its adapter.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter forces a constraint failure and asserts the kind, the code, the retry flag and a non-empty source.
- [ ] A unit test per adapter forces a deadline and asserts the kind `Timeout`.
- [ ] A test per adapter reads a row type from a table that lacks one of its columns and asserts the kind `SchemaMismatch`.
- [ ] A unit test of `sc-runtime-db-sqlite` maps the SQLite results for a full database and for a read-only database to the kind `Unavailable`.
- [ ] Unit tests of `sc-runtime-db-sqlx` map to the kind `Unavailable` the PostgreSQL states 53100 (disk full) and 25006 (read-only transaction) and the MySQL 8.4 errors 1114 (table full), 1290 and 1836 (read-only server), and MySQL error 1792 through its state 25006: `postgres_disk_full_and_read_only_are_unavailable`, `mysql_full_and_read_only_errors_are_unavailable`.
- [ ] A test per `sc-runtime-db-sqlx` engine against a real server writes in a read-only transaction and asserts the kind `Unavailable`: `read_only_session_write_is_unavailable`.
- [ ] A test per `sc-runtime-db-sqlx` engine against a real server reads a stored column whose type the adapter does not support and asserts the kind `SchemaMismatch`: `unsupported_stored_column_type_is_schema_mismatch`.
- [ ] The test `missing_required_column_is_constraint` of `sc-runtime-db-sqlx` against a real MySQL server writes a row that omits a required column (MySQL error 1364) and asserts the kind `Constraint`.
- [ ] A test per `sc-runtime-db-sqlx` engine against a real server reads stored text as an integer column and asserts the kind `SchemaMismatch`: `stored_text_value_decoded_as_integer_is_schema_mismatch`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0006

## REQ-STO-0005: The async contract is a cargo feature in its own folder, and sc-storage has no blocking contract

**Status:** Active  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-04  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: Sync-over-async is a blocking function that drives a future to completion with `block_on`. The async folder of a crate is its directory `src/async_impl/`. The blocking folder of a crate is its directory `src/blocking/`. An async function is a function that is declared `async fn` or that returns `impl Future`. An async item is a trait that has an async function, an implementation of such a trait, or an async function. A blocking item is a trait whose methods read or write stored rows without an async function, or an implementation of such a trait. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`.

**MUST statements:**

- `sc-storage` MUST export `Storage<T>` when the cargo feature `async` is enabled.
- Every async item of `sc-storage` MUST be defined in the async folder of `sc-storage`.
- A blocking item that a later version adds to `sc-storage` MUST be defined in the blocking folder of `sc-storage` behind a cargo feature named `blocking`.
- The default features of `sc-storage` MUST be `async` alone.
- `cargo test -p sc-storage --no-default-features` MUST succeed.

**MUST NOT statements:**

- `sc-storage` MUST NOT export a blocking item.
- `sc-storage` MUST NOT declare a cargo feature named `blocking`.
- A blocking item in this workspace MUST NOT call `block_on`.
- A file of the async folder of `sc-storage` MUST NOT name the path `crate::blocking`.
- A file of `sc-storage` outside its async folder MUST NOT contain `async fn`.

### Rationale

The owner ruled on 2026-12-02 that the async and blocking code sit in separate folders, that a crate compiles with both features together, and that the layout copies reqwest: async by default, `blocking` as a module behind a feature of that name. sc-runtime is a Tokio application (PRD-ENG-1), so async is the default. The blocking contract is never sync-over-async (PRD-ENG-2). Amended 2026-12-04 by lead decision (bead run-7y72.sto.13): the trait `BlockingStorage<T>` and the feature `blocking` are removed. The trait had no atomic unit of several row operations, no adapter of this workspace implemented it and no consumer called it, so it was a contract without an implementation. The folder layout of the owner ruling stands: a blocking contract that a consumer needs is added in the blocking folder behind the feature `blocking`, by a record that names the consumer.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-storage` exits 0 with the default features, and the check `sc-storage-no-default-features` of `sc-lint.toml` exits 0.
- [ ] `rg 'crate::blocking' crates/sc-storage/src/async_impl` prints nothing.
- [ ] `rg 'async fn|impl Future' crates/sc-storage/src --glob '!**/async_impl/**'` prints nothing.
- [ ] `rg 'BlockingStorage|feature = "blocking"' crates/sc-storage` prints nothing, and `crates/sc-storage/Cargo.toml` lists no feature `blocking`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0007

## REQ-STO-0006: One storage contract for SQLite, Postgres and MySQL

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The cargo tree of a crate is the output of `cargo tree -p <crate> -e normal --prefix none`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A row type is a Rust type that implements `StorageRow`. `sc-runtime-db-sqlite` is the workspace crate that implements the storage traits on SQLite. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. The conformance suite is the set of generic test functions, written against `Storage<T>` and `AtomicStorage` alone, that the acceptance tests of REQ-STO-0001 to REQ-STO-0004 and of REQ-STO-0012 name per adapter. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter crate is `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx`.

**MUST statements:**

- `sc-storage` MUST hold the conformance suite behind its cargo feature `conformance`.
- The default features of `sc-storage` MUST leave the cargo feature `conformance` off.
- Each adapter crate MUST run the conformance suite from its tests.
- The conformance suite MUST hold every test that an acceptance criterion of REQ-STO-0001 to REQ-STO-0004 and of REQ-STO-0012 names per adapter.
- `sc-runtime-db-sqlite` MUST implement `Storage<T>` for every row type.
- `sc-runtime-db-sqlite` MUST implement `AtomicStorage`.
- `sc-runtime-db-sqlx` MUST implement `Storage<T>` for every row type on Postgres.
- `sc-runtime-db-sqlx` MUST implement `Storage<T>` for every row type on MySQL.
- `sc-runtime-db-sqlx` MUST implement `AtomicStorage` on Postgres.
- `sc-runtime-db-sqlx` MUST implement `AtomicStorage` on MySQL.

**MUST NOT statements:**

- The cargo tree of `sc-storage` MUST NOT list `rusqlite`.
- The cargo tree of `sc-storage` MUST NOT list `sqlx-core`.
- The cargo tree of `sc-storage` MUST NOT list another crate of this workspace.

### Rationale

PRD-STO-2: SQLite, Postgres and MySQL are interchangeable behind the storage trait. The contract crate sits below every adapter and every consumer (ADR-RUN-0022 decision 2). The set of engines is closed for release 0.5.0 at SQLite, Postgres and MySQL, and a further engine is added by amending this record and REQ-RUN-0333.

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite passes with each of the three engines.
- [ ] Each test that an acceptance criterion of REQ-STO-0001 to REQ-STO-0004 and of REQ-STO-0012 names per adapter is a function of the conformance suite.
- [ ] `rg conformance crates/sc-runtime-db-sqlite/tests crates/sc-runtime-db-sqlx/tests` prints a call of the suite in each crate.
- [ ] The cargo tree of `sc-storage` contains none of the three names.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0022

## REQ-STO-0012: A bounded read, a count and a delete by key

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A key is the ordered list of the values of a row's key columns. A column value is a value of the enum `StorageValue`. A condition is one column of the row type, one filter operator and one column value; for the operator `In` it holds a list of column values in place of the one, and for the operators `IsNull` and `IsNotNull` it holds no column value. `Filter`, `Condition` and `Order` are the types of `sc-storage` that hold a filter, a condition and an order. A filter is a list of conditions. A row meets a filter when it meets every condition of the filter. An order is one column of the row type and a direction, ascending or descending. A limit is the largest number of rows that one call returns. A transaction handle is the value the adapter passes to the producer of a transaction. `StorageError` is the error type of `sc-storage`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

**MUST statements:**

- `sc-storage` MUST define the enum `StorageValue` with the variants null, integer, real, text and blob.
- The integer variant of `StorageValue` MUST hold an `i64`.
- The real variant of `StorageValue` MUST hold an `f64`.
- The text variant of `StorageValue` MUST hold a `String`.
- The blob variant of `StorageValue` MUST hold a `Vec<u8>`.
- `StorageValue` MUST be marked `#[non_exhaustive]`.
- The type `Filter` MUST have no public field.
- The type `Condition` MUST have no public field.
- The type `Order` MUST have no public field.
- `sc-storage` MUST define one enum of filter operators with the variants `Eq`, `Lt`, `Le`, `Gt`, `Ge`, `In`, `IsNull` and `IsNotNull`.
- The enum of filter operators MUST be marked `#[non_exhaustive]`.
- `Storage<T>::read_where` MUST take one `Filter`.
- `Storage<T>::read_where` MUST take one `Order`.
- `Storage<T>::read_where` MUST take its limit as a `std::num::NonZeroU32`.
- `Storage<T>::read_where` MUST return only rows that meet the filter.
- `Storage<T>::read_where` MUST return its rows in the order.
- `Storage<T>::read_where` MUST return rows that are equal in the order column in ascending key order.
- `Storage<T>::read_where` MUST return no more rows than the limit.
- `Storage<T>::count` MUST return the number of stored rows of type `T` that meet the given filter.
- `Storage<T>::delete` MUST remove the stored row of type `T` that has the given key.
- `Storage<T>::delete` MUST return whether it removed a row.
- Every row MUST meet a filter that has no condition.
- A condition whose column value is null MUST be met by no row.
- A condition with the operator `In` and an empty list MUST be met by no row.
- A condition with the operator `IsNull` MUST be met by every row whose value in its column is null.
- A condition with the operator `IsNull` MUST be met by no row whose value in its column is not null.
- A condition with the operator `IsNotNull` MUST be met by every row whose value in its column is not null.
- A condition with the operator `IsNotNull` MUST be met by no row whose value in its column is null.
- A call whose filter or order names a column that the row type does not list MUST return the `StorageError` with code `STO.UNKNOWN_COLUMN`.
- A call whose filter holds more than 1,000 column values MUST return the `StorageError` with code `STO.FILTER_TOO_LARGE`.
- A call that passes a real column value that is not a number MUST return the `StorageError` with code `STO.INVALID_VALUE`.
- The kind of the `STO.INVALID_VALUE` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.INVALID_VALUE` error.
- The kind of the `STO.UNKNOWN_COLUMN` error MUST be `Other`.
- The kind of the `STO.FILTER_TOO_LARGE` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.UNKNOWN_COLUMN` error.
- `retryable()` MUST be false on the `STO.FILTER_TOO_LARGE` error.
- An adapter MUST compare two text column values by their UTF-8 bytes.
- An adapter MUST order text column values by their UTF-8 bytes.
- In an ascending order, a row whose order column is null MUST come before every row whose order column is not null.
- In a descending order, a row whose order column is null MUST come after every row whose order column is not null.
- The transaction handle MUST provide `read_where` for any row type.
- The transaction handle MUST provide `count` for any row type.

**MUST NOT statements:**

- An adapter MUST NOT place a column value of a filter in SQL text.

### Rationale

The architecture review ruled on 2026-12-02 that the bounded read, the count and the delete by key are in the contract from the first commit: `sc-cron` (REQ-CRON-0021) needs them. A required limit bounds the cost of every filtered read. The wider filter (`!=`, `LIKE`, `OR`, several order columns) is not in the contract; the operator enum is non-exhaustive so that wave adds operators without a breaking change. A comparison with null is never true in SQL on the three engines, so a condition with a null column value matches nothing; `IsNull` and `IsNotNull` are the tests for null. The architecture review ruled on 2026-12-02 that these two operators are in the contract now: `sc-cron` selects its active rows by a null ended time, and no column repeats that state. The transaction handle has no delete (REQ-STO-0003). `Filter`, `Condition` and `Order` have no public field and are built through functions, so a later change adds `OR` and further order columns as new functions without changing the signature of `read_where`. The consumer's create statements choose the column type on each engine (REQ-STO-0002); the adapter binds an `i64`, an `f64`, a string or bytes. Byte order for text and a fixed place for null make one result on the three engines: SQLite does this by default. The Postgres adapter adds the collation `"C"` and states the null order in its SQL: `NULLS FIRST` for an ascending order and `NULLS LAST` for a descending order, because the Postgres default is the reverse. The MySQL adapter orders a text column through the `BINARY` operator; MySQL has no clause for the null order and places null first in an ascending order and last in a descending order, which is the required order, so the MySQL adapter states none. The conformance suite reads the null order on each engine. The 1,000-value bound is under the smallest statement-parameter limit of the three engines (32,766 on SQLite). SQLite stores a real that is not a number as null and the server engines do not, so such a value is refused on every engine. What a condition returns when its column value has another type than the stored column is not specified, and the conformance suite does not test it. The transaction handle's type is recorded in REQ-STO-0003.

### Success Criteria

**Acceptance Criteria:**

- [ ] The async folder of `sc-storage` declares `read_where`, `count` and `delete` on `Storage<T>`.
- [ ] A unit test per adapter stores five rows, calls `read_where` with one condition, a descending order and a limit of 3, and asserts the three rows and their order.
- [ ] A unit test per adapter calls `read_where` with two conditions and asserts that every returned row meets both.
- [ ] A unit test per adapter calls `read_where` with one condition of each operator and asserts the rows.
- [ ] A unit test per adapter stores one row with a null column value and one row with a value in that column, and asserts the row of `IsNull` and the row of `IsNotNull` on that column.
- [ ] A unit test per adapter orders text values that differ in letter case and in a non-ASCII character and asserts byte order.
- [ ] A unit test per adapter orders rows of which one has a null order column, ascending and descending, and asserts the place of that row.
- [ ] A unit test per adapter deletes one row of a row type with two key columns and reads the row that shares its first key value.
- [ ] A unit test builds a filter of 1,001 column values and asserts the code `STO.FILTER_TOO_LARGE`.
- [ ] A unit test writes a row whose real column value is not a number and asserts the code `STO.INVALID_VALUE`.
- [ ] A unit test per adapter stores three rows that are equal in the order column and asserts that `read_where` returns them in ascending key order.
- [ ] A unit test per adapter asserts the result of `count` for a filter with no condition, for one condition of each operator, for a null column value and for `In` with an empty list.
- [ ] A unit test per adapter deletes a stored key and receives true, deletes it again and receives false, and reads no row for it.
- [ ] A unit test per adapter names a column that the row type does not list and asserts the code `STO.UNKNOWN_COLUMN`, the kind `Other` and `retryable()` false.
- [ ] A unit test per adapter writes a row inside a transaction and reads it with `read_where` and counts it with `count` through the transaction handle before the commit.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
