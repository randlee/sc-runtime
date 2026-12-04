# sc-storage Requirements

**Status:** Active as of 2026-12-02. Decisions: [ADR-RUN-0023](../architecture.md) and [ADR-RUN-0024](../architecture.md).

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

- A public function of `sc-storage` MUST NOT panic.

### Rationale

PRD-STO-1 states the contract: `Storage<T>` reads and writes `T`. PRD-ENG-8 requires typed results and no panic on a public path. Replacement on the same key keeps the rule of ADR-RUN-0307. The owner decided on 2026-12-02 (issue randlee/sc-runtime#240) that a key is an ordered list of columns. Further items of the port follow `docs/plans/phase-f/storage-design/extension-plan.md` and are not requirements yet.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test passes a key of one value for a row type with two key columns and asserts the code `STO.KEY_MISMATCH`, the kind `Other` and `retryable()` false.
- [ ] A unit test defines a row type whose key column is not among its columns and asserts the code `STO.INVALID_ROW_TYPE`, the kind `Other` and `retryable()` false.
- [ ] `crates/sc-storage/src/lib.rs` exports `Storage<T>` with `read`, `read_all` and `write`.
- [ ] A unit test per adapter writes a row, reads it by key, reads a missing key, writes the same key again and reads all rows.
- [ ] The same unit test passes per adapter for a row type whose key has two columns, and a row that differs in one key column is a second stored row.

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
- An adapter crate MUST quote every table name that it places in SQL.
- An adapter crate MUST quote every column name that it places in SQL.
- An adapter crate MUST pass every column value as a parameter of the SQL statement.

**MUST NOT statements:**

- A method of `Storage<T>` MUST NOT take SQL text as an argument.
- `sc-storage` MUST NOT define a row type outside items behind its cargo feature `conformance`.
- An adapter crate MUST NOT define a row type outside its tests.

### Rationale

Consumer tables stay out of the engines, so one engine serves every consumer and a consumer changes engine without changing its row code (PRD-STO-2, PRD-STO-5). A consumer's table is created from the consumer's schema spec (ADR-RUN-0024). The conformance suite of REQ-STO-0006 needs row types of its own, so the rule for `sc-storage` leaves out the items behind its cargo feature `conformance`. The consumer's create statements must declare the key columns as the primary key or as a unique key, because `write` replaces by key; an adapter does not check it.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` exports `StorageRow` with the table, key columns, columns, encode and decode items.
- [ ] `rg 'impl StorageRow for' crates/sc-storage/src crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints no line outside a `#[cfg(test)]` module and outside an item behind the cargo feature `conformance` of `sc-storage`.
- [ ] A unit test per adapter stores a row whose text value contains a quote character and reads the same value back.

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

Definitions: A producer is the caller's function that returns the future of one transaction run. A transaction handle is the value the adapter passes to the producer. A statement about what `transaction` does is verified by a unit test. `TransactionSpec` is the struct of `sc-storage` that a caller passes to `AtomicStorage::transaction`. A row type is a Rust type that implements `StorageRow`. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A row operation is one call of a row method of the transaction handle. A producer run is one call of the producer together with the future that the call returns. `R` is the type of the value that a successful producer run returns. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). A column value is a value of the enum `StorageValue` (REQ-STO-0012). `Transaction` is the struct of `sc-storage` that is the transaction handle of every adapter. It privately holds a `&mut dyn TransactionDriver` and a `TransactionMode`, and an adapter builds it with `Transaction::new(driver, mode)`. `&mut Transaction` is an exclusive reference to a `Transaction`. The row methods of `Transaction` are six async functions, each generic over a row type `T` and with the error type `StorageError`: `read` takes a key as `&[StorageValue]` and gives `Option<T>`; `write` and `insert` take `&T` and give `()`; `delete` takes a key as `&[StorageValue]` and gives `bool`; `read_where` takes `&Filter`, `&Order` and a `NonZeroU32` limit and gives `Vec<T>`; `count` takes `&Filter` and gives `u64`. `TransactionDriver` is the trait of `sc-storage` for the adapter's side of one open transaction; it requires `Send`. It has seven methods: the six row-operation methods of the same names and `transaction_aborted`, which takes `&StorageError` and reports whether the database aborted the transaction. Each row-operation method takes `&mut self` and a `RowDescription`, takes an owned `Vec<StorageValue>` where the row method takes `&T`, gives `Vec<StorageValue>` where the row method gives `T`, and returns a `TransactionFuture`. `RowDescription` is the struct of `sc-storage` (`Clone`, `Copy`, `Debug`) that holds a row description (REQ-STO-0001) in three public fields: `table` of type `&'static str`, and `columns` and `key_columns` of type `&'static [&'static str]`. `TransactionFuture<'a, R>` is the alias of `sc-storage` for `Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>`: a boxed `Send` future that may borrow for the lifetime `'a`. `for<'a> FnMut(&'a mut Transaction<'_>) -> Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>` is the Rust bound of a function that can be called more than once, takes a `&mut Transaction`, and returns a `TransactionFuture<'a, R>`. `TransactionMode` is the enum of `sc-storage` (`Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`) for the mode of a transaction: `ReadOnly` is the mode read-only and `ReadWrite` is the mode read-write. A read-only transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-only. `TransactionSpec` (`Clone`, `Debug`) is built with `TransactionSpec::new(name, mode)` from a name that converts into a `String`; `name()` gives the name as `&str` and `mode()` gives the `TransactionMode`. A retry is a further producer run that an adapter starts inside one `AtomicStorage::transaction` call. `STO.READ_ONLY_TRANSACTION` is a code of `StorageError`. A transaction commits when the adapter makes the row operations of its producer run permanent in the database. The stored rows are the rows that the database holds. Transactions run one at a time when each one starts after the one before it has committed. A `'static` producer is a producer whose type meets the Rust bound `'static`.

**MUST statements:**

- `AtomicStorage::transaction(spec, producer)` MUST commit every row operation of one producer run together.
- `AtomicStorage::transaction(spec, producer)` MUST discard every row operation of a producer run that returns an error.
- The read-write transactions that commit MUST leave the stored rows that running them one at a time, in some order, leaves.
- The transaction handle MUST provide `read` for any row type.
- The transaction handle MUST provide `write` for any row type.
- The transaction handle MUST provide `insert` for any row type.
- The transaction handle MUST provide `delete` for any row type.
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
- A call of `delete` through the handle of a read-only transaction MUST return the `StorageError` with code `STO.READ_ONLY_TRANSACTION`.
- The kind of the `STO.READ_ONLY_TRANSACTION` error MUST be `Other`.
- `retryable()` MUST be false on the `STO.READ_ONLY_TRANSACTION` error.
- An adapter MUST start a retry only for a producer run or commit that returned the kind `Conflict`.

**MUST NOT statements:**

- `AtomicStorage::transaction` MUST NOT require a `'static` producer.
- `Transaction` MUST NOT call its `TransactionDriver` for a call that returns the code `STO.READ_ONLY_TRANSACTION`.

### Rationale

PRD-STO-6 requires several row operations as one atomic unit, and PRD-STO-7 prefers a transaction future. A fresh future per retry and a non-exhaustive spec leave room for a transaction's own retry logic (PRD-STO-8). The owner approved the transaction handle's type and the bound on the producer on 2026-12-03, and this record holds them; a blocking form of `AtomicStorage` is not recorded (ADR-RUN-0023 decision 14). The first contract and SQLite work (run-0m42.1, run-0m42.2) does not meet this record; the typed-transaction work (run-0m42.7) does. The handle is one concrete struct because a stored producer, such as the data step of REQ-STO-0010, must name its handle type. Row typing and the read-only refusal live once in `Transaction`, and an adapter implements six operations on column values. The handle is lent by reference, so no row operation can follow the end of a producer run. A producer's future cannot borrow the caller's local variables; each run clones or shares its inputs. The producer's error type is `StorageError`, so a producer reports a refusal of its own domain as a successful value. `TransactionSpec` and `TransactionMode` are outside the async and blocking folders so that a later blocking form can use them; `TransactionMode` is not marked `#[non_exhaustive]`. Without the read-only rule a write in a read-only transaction would succeed on a `:memory:` SQLite database (REQ-DBSQ-0013).

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter runs a transaction that writes two row types and then fails, and reads neither row afterwards.
- [ ] A unit test per adapter runs a transaction that writes two row types and succeeds, and reads both rows afterwards.
- [ ] A unit test per adapter runs a transaction that inserts a row, reads it, deletes it and reads no row for its key, each through the transaction handle.
- [ ] A test on each server engine runs two producers: the first reads key A and key B and inserts A when B is absent, the second reads both and inserts B when A is absent; each producer signals after its reads and waits for the other's signal before its insert on its first run; the test reads exactly one of A and B after both end.
- [ ] On SQLite the first producer signals after its reads and waits for a signal from the test; the second producer is started after that signal with a shortened deadline option and returns the kind `Timeout`; the test then releases the first producer and reads A and not B after it commits.
- [ ] `crates/sc-storage/src/lib.rs` exports `TransactionSpec`, and the declaration of `TransactionSpec` is marked `#[non_exhaustive]`.
- [ ] A unit test of `sc-storage` calls each of `write`, `insert` and `delete` through a `Transaction` of the mode `ReadOnly` over a test `TransactionDriver` that counts its calls, and asserts for each the code `STO.READ_ONLY_TRANSACTION`, the kind `Other`, `retryable()` false and a count of zero.
- [ ] A unit test per adapter calls each of `write`, `insert` and `delete` through the handle of a read-only transaction and asserts the code `STO.READ_ONLY_TRANSACTION`.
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
- An adapter MUST return the kind `SchemaMismatch` for a schema registration that it refused.
- An adapter MUST return the kind `Other` for a failure that fits none of the kinds `Constraint`, `Timeout`, `Closed`, `Conflict` and `SchemaMismatch`.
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

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0006

## REQ-STO-0005: Async and blocking contracts are cargo features in separate folders

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: Sync-over-async is a blocking function that drives a future to completion with `block_on`. The async folder of a crate is its directory `src/async_impl/`. The blocking folder of a crate is its directory `src/blocking/`. An async function is a function that is declared `async fn` or that returns `impl Future`. An async item is a trait that has an async function, an implementation of such a trait, or an async function. A blocking item is `BlockingStorage<T>`, an implementation of it, the blocking `register_schema`, or the blocking schema driver trait. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`.

**MUST statements:**

- `sc-storage` MUST export `Storage<T>` when the cargo feature `async` is enabled.
- `sc-storage` MUST export the blocking trait `BlockingStorage<T>` from its module `blocking` when the cargo feature `blocking` is enabled.
- Every async item of `sc-storage` MUST be defined in the async folder of `sc-storage`.
- Every blocking item of `sc-storage` MUST be defined in the blocking folder of `sc-storage`.
- `BlockingStorage<T>::read` MUST return what `Storage<T>::read` returns for the same stored rows.
- `BlockingStorage<T>::read_all` MUST return what `Storage<T>::read_all` returns for the same stored rows.
- `BlockingStorage<T>::write` MUST store what `Storage<T>::write` stores for the same row.
- The default features of `sc-storage` MUST be `async` alone.
- `cargo check -p sc-storage --no-default-features --features blocking` MUST succeed.
- `cargo check -p sc-storage --features async,blocking` MUST succeed.

**MUST NOT statements:**

- An implementation of `BlockingStorage<T>` in this workspace MUST NOT call `block_on`.
- A file of the blocking folder of `sc-storage` MUST NOT name the module `async_impl`.
- A file of the async folder of `sc-storage` MUST NOT name the path `crate::blocking`.
- A file of `sc-storage` outside its async folder MUST NOT contain `async fn`.

### Rationale

The owner ruled on 2026-12-02 that the async and blocking code sit in separate folders, that a crate compiles with both features together, and that the layout copies reqwest: async by default, `blocking` as a module behind a feature of that name. sc-runtime is a Tokio application (PRD-ENG-1), so async is the default. The blocking contract keeps the existing blocking writer usable and is never sync-over-async (PRD-ENG-2). The blocking contract has no atomic unit of several row operations; a blocking consumer of the SQLite adapter gets one from `SqliteWriter::transaction` (REQ-DBSQ-0014), which is outside this contract.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-storage` exits 0 with the default features, with `--no-default-features --features blocking`, and with `--features async,blocking`.
- [ ] `rg block_on` over every `impl BlockingStorage` item prints nothing.
- [ ] `rg async_impl crates/sc-storage/src/blocking` prints nothing.
- [ ] `rg 'crate::blocking' crates/sc-storage/src/async_impl` prints nothing.
- [ ] `rg 'async fn|impl Future' crates/sc-storage/src --glob '!**/async_impl/**'` prints nothing.
- [ ] `rg 'BlockingStorage' crates/sc-storage/src --glob '!blocking/**' --glob '!lib.rs'` prints nothing.
- [ ] `rg 'fn register_schema|trait SchemaDriver' crates/sc-storage/src --glob '!blocking/**' --glob '!async_impl/**'` prints nothing.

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

## REQ-STO-0007: A schema spec describes one owner's schema for each engine

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. An engine is SQLite, Postgres or MySQL. `sc-storage` is the workspace crate that holds the storage traits. `sc-runtime-db-sqlite` is the workspace crate that implements the storage traits on SQLite. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. Cron is the scheduler feature of a generated application.

**MUST statements:**

- `sc-storage` MUST export the type `SchemaSpec`.
- `sc-storage` MUST export the type `UpgradeStep`.
- `sc-storage` MUST export the type `StorageEngine`.
- A schema spec MUST carry its schema owner.
- A schema spec MUST carry its target version as text.
- A schema spec MUST carry its create statements separately for each engine that the schema owner supports.
- A schema spec MUST carry its upgrade steps in order.
- An upgrade step MUST carry the schema version it starts from.
- An upgrade step MUST carry the schema version it ends at.
- An upgrade step MUST carry its statements separately for each engine that the schema owner supports.
- `StorageEngine` MUST be marked `#[non_exhaustive]`.

**MUST NOT statements:**

- The source of `sc-storage` MUST NOT name `cron`.
- The source of `sc-runtime-db-sqlite` MUST NOT name `cron`.
- The source of `sc-runtime-db-sqlx` MUST NOT name `cron`.

### Rationale

The owner ruled on 2026-12-02 that every application and feature owns its schema and migrations, versioned independently per consumer as sc-agent does, and that the storage core supplies the tools. A schema is SQL text, and one SQL string does not run on three engines (ADR-RUN-0301 decision 4), so a spec carries statements per engine. The library holds no consumer's schema, so atm-core and sc-agent can move onto it later. Schema registration (REQ-STO-0007 to REQ-STO-0011, REQ-DBSQ-0016, REQ-DBSX-0003) is outside the first contract and SQLite work (run-0m42.1, run-0m42.2); the architecture review ruled so on 2026-12-02.

### Success Criteria

**Acceptance Criteria:**

- [ ] `rg -i cron crates/sc-storage/src crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints nothing.
- [ ] A unit test builds a schema spec with statements for two engines and two upgrade steps.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024
- ADR-RUN-0022

## REQ-STO-0008: Schema versions are stored per owner

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. A schema driver is the trait of `sc-storage` that an adapter implements to do the engine work of schema registration.  An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. The table lock is the one lock of a database that every schema driver takes before it creates the table `schema_versions`.

**MUST statements:**

- An adapter MUST store the stored version of each schema owner as one row of the table `schema_versions`.
- A schema driver MUST create the table `schema_versions` when the database has none.
- A schema driver MUST hold the table lock while it creates the table `schema_versions`.
- A row of `schema_versions` MUST hold the schema owner as text in its primary-key column `owner`.
- A row of `schema_versions` MUST hold the stored version as text in its column `schema_version`.
- `schema_version` MUST return the stored version of the schema owner it is given.
- `schema_version` MUST return no version for a schema owner that has no row.
- `schema_version` MUST return no version when the database has no table `schema_versions`.

**MUST NOT statements:**

- Registering the schema of one schema owner MUST NOT change the `schema_versions` row of another schema owner.

### Rationale

One row per owner is sc-agent's model (ADR-SAG-0023): each consumer versions its tables without knowing the others. atm-core keeps one version for the whole database, which ties every consumer's release to one number. The table is shared by every owner, so its creation needs a lock that is not an owner's.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter registers two schema owners at different versions, upgrades one, and reads both stored versions.
- [ ] A test per adapter starts the registrations of two schema owners on an empty database, and asserts that both return success and that both stored versions are read.
- [ ] A unit test per adapter calls `schema_version` on an empty database and receives no version.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024

## REQ-STO-0009: Registering a schema creates it or upgrades it along a complete path

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. A schema driver is the trait of `sc-storage` that an adapter implements to do the engine work of schema registration. The upgrade path is the ordered list of upgrade steps that leads from the stored version to the target version. The registration lock of a schema owner is a lock that every registration of that schema owner takes before it runs a statement. A compare-and-set is an update that changes a row only when the row still holds an expected value. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

**MUST statements:**

- `sc-storage` MUST export an async `register_schema` when the cargo feature `async` is enabled.
- `sc-storage` MUST export a blocking `register_schema` from its module `blocking` when the cargo feature `blocking` is enabled.
- For a schema owner that has no stored version, `register_schema` MUST run the create statements of the adapter's engine.
- For a schema owner that has no stored version, `register_schema` MUST store the target version after the create statements have run.
- When the stored version equals the target version, `register_schema` MUST change nothing.
- When the stored version differs from the target version, `register_schema` MUST find the upgrade path before it changes the database.
- `register_schema` MUST return the kind `SchemaMismatch` when no upgrade path exists.
- `register_schema` MUST return the kind `SchemaMismatch` when the schema spec has no statements for the adapter's engine.
- `register_schema` MUST run the upgrade steps of the upgrade path in their order.
- A schema driver MUST store the end version of an upgrade step with a compare-and-set on its start version.
- A schema driver MUST hold the registration lock of the schema owner while it creates the schema.
- A schema driver MUST hold the registration lock of the schema owner while it runs an upgrade step.
- A schema driver MUST read the stored version again after it takes the registration lock.
- A schema driver that finds the end version of an upgrade step stored MUST skip that upgrade step.
- A schema driver that finds a stored version when it is about to create the schema MUST skip the create statements.
- When two calls register the same schema spec at the same time, each upgrade step MUST take effect one time.
- When two calls register the same schema spec at the same time, both calls MUST return success.
- `register_schema` MUST return the kind `SchemaMismatch` for a schema spec in which two upgrade steps start from the same schema version.
- `register_schema` MUST return the kind `SchemaMismatch` for a schema spec whose upgrade steps lead back to a schema version that they left.
- `register_schema` MUST return the kind `SchemaMismatch` when an upgrade step of the upgrade path carries no statement list for the adapter's engine.
- The code that finds the upgrade path MUST exist once, in `sc-storage`.
- `sc-storage` MUST compare schema versions for equality only.

**MUST NOT statements:**

- `register_schema` MUST NOT change a database whose stored version is not on a path to the target version.

### Rationale

This is the algorithm of sc-agent's `Db::register_schema`: create or upgrade, verify a complete path first, refuse an unknown or newer stored version, re-read the version inside the step and skip a step that another process finished, and guard each step with a compare-and-set. Keeping the path search in the port crate gives every engine and every consumer one copy.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter registers a schema on an empty database and reads the target version.
- [ ] A unit test per adapter registers the same schema spec twice and observes no change the second time.
- [ ] A unit test per adapter upgrades across two upgrade steps and reads the target version.
- [ ] A unit test per adapter stores a version that no upgrade step starts from, asserts `SchemaMismatch`, and reads the same tables and the same stored version afterwards.
- [ ] A test per adapter starts two registrations of one schema spec whose upgrade step inserts one row, and asserts that both return success and that one row exists after both end.
- [ ] A test per adapter starts two registrations of one schema spec on an empty database, and asserts that both return success.
- [ ] A unit test of `sc-storage` asserts `SchemaMismatch` for a spec with two steps from one version and for a spec whose steps form a cycle.
- [ ] A unit test per adapter registers a schema spec whose upgrade path has three upgrade steps, the last without statements for the adapter's engine, asserts `SchemaMismatch`, and reads the start version.
- [ ] A unit test of `sc-storage` finds the path through three upgrade steps with no adapter.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024
- ADR-RUN-0006

## REQ-STO-0010: An upgrade step can migrate data

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. A data step is a producer that an upgrade step runs with a transaction handle to change stored rows. The async folder of a crate is its directory `src/async_impl/`. The upgrade path is the ordered list of upgrade steps that leads from the stored version to the target version.  `sc-storage` is the workspace crate that holds the storage traits. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`.

**MUST statements:**

- An upgrade step MUST accept one optional data step.
- `UpgradeStep` MUST be marked `#[non_exhaustive]`.
- `UpgradeStep` MUST hold its data step in a field that exists only when the cargo feature `async` is enabled.
- The method that gives an upgrade step its data step MUST be defined in the async folder of `sc-storage`.
- The blocking `register_schema` MUST return the kind `SchemaMismatch` for an upgrade path that has a data step.
- An adapter MUST run the data step of an upgrade step after the statements of that upgrade step.
- An adapter MUST run a data step inside the transaction that stores the end version of its upgrade step.
- When a data step fails, the stored version MUST stay at the start version of its upgrade step.
- When a data step fails, the rows that the data step wrote MUST be absent.

### Rationale

Consumers move data as well as tables: judge-jev and plan-anchor will move their JSON output into SQLite. Running the data step in the transaction that stores the version makes a half-migrated store impossible to observe as migrated. A data step is async, so it exists under the feature `async` only; `UpgradeStep` is non-exhaustive, so no code outside `sc-storage` builds it with a struct literal and the feature-gated field breaks no caller; a blocking data step waits for a blocking transaction, which no record defines yet, and until then the blocking form refuses such a path instead of skipping the data. The data step uses the transaction handle, which is among the items that ADR-RUN-0023 decision 14 lists as not yet recorded; this record is provisional until they are recorded.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter runs an upgrade step whose data step inserts the rows of a JSON document that the test supplies, and reads those rows and the end version.
- [ ] A unit test per adapter runs an upgrade step whose data step fails after one insert, and reads no row and the start version.
- [ ] A unit test built with the features `async` and `blocking` together calls the blocking `register_schema` with an upgrade path that has a data step and asserts `SchemaMismatch` and the start version.
- [ ] `cargo check -p sc-storage --no-default-features --features blocking` exits 0.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024

## REQ-STO-0011: Adapters implement one schema driver trait

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. A schema driver is the trait of `sc-storage` that an adapter implements to do the engine work of schema registration.  A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. `StorageEngine` is the enum of `sc-storage` that names one database engine.

**MUST statements:**

- `sc-storage` MUST export the async trait `SchemaDriver` when the cargo feature `async` is enabled.
- `sc-storage` MUST export the blocking trait `SchemaDriver` from its module `blocking` when the cargo feature `blocking` is enabled.
- `register_schema` MUST take the schema driver of an adapter and a schema spec.
- `schema_version` MUST take the schema driver of an adapter and a schema owner.
- A schema driver MUST offer one method that returns its `StorageEngine`.
- A schema driver MUST offer one method that reads the stored version of a schema owner.
- A schema driver MUST offer one method that creates a schema and stores its target version.
- A schema driver MUST offer one method that runs one upgrade step and stores its end version.

**MUST NOT statements:**

- `register_schema` MUST NOT run a schema statement by any way but the schema driver.

### Rationale

The engine work of a creation or of a step must be one operation, because its statements, its data step and its version must commit together where the engine allows. The loop over the steps exists once in async form and once in blocking form; the path search they both call exists once. Whether the functions take the driver through a generic or through a trait object is among the items that ADR-RUN-0023 decision 14 lists as not yet recorded, and this record is provisional until they are recorded.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test of `sc-storage` runs `register_schema` on a schema driver written in the test, with no adapter, and reads the calls it received in order.
- [ ] A unit test of `sc-storage` runs `register_schema` on a test driver whose `StorageEngine` has no statements in the schema spec, asserts `SchemaMismatch`, and reads no create call.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024

## REQ-STO-0012: A bounded read, a count and a delete by key

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A key is the ordered list of the values of a row's key columns. A column value is a value of the enum `StorageValue`. A condition is one column of the row type, one filter operator and one column value; for the operator `In` it holds a list of column values in place of the one, and for the operators `IsNull` and `IsNotNull` it holds no column value. `Filter`, `Condition` and `Order` are the types of `sc-storage` that hold a filter, a condition and an order. A filter is a list of conditions. A row meets a filter when it meets every condition of the filter. An order is one column of the row type and a direction, ascending or descending. A limit is the largest number of rows that one call returns. A transaction handle is the value the adapter passes to the producer of a transaction. `BlockingStorage<T>` is the blocking trait of `sc-storage`. `StorageError` is the error type of `sc-storage`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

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
- `BlockingStorage<T>::read_where` MUST return what `Storage<T>::read_where` returns for the same stored rows.
- `BlockingStorage<T>::count` MUST return what `Storage<T>::count` returns for the same stored rows.
- `BlockingStorage<T>::delete` MUST remove what `Storage<T>::delete` removes for the same key.

**MUST NOT statements:**

- An adapter MUST NOT place a column value of a filter in SQL text.

### Rationale

The architecture review ruled on 2026-12-02 that the bounded read, the count and the delete by key are in the contract from the first commit: `sc-cron` (REQ-CRON-0021, REQ-CRON-0022) and the read benchmark of NFR-DBSQ-0002 need them. A required limit bounds the cost of every filtered read. The wider filter (`!=`, `LIKE`, `OR`, several order columns) is wave 1 of `docs/plans/phase-f/storage-design/extension-plan.md`; the operator enum is non-exhaustive so that wave adds operators without a breaking change. A comparison with null is never true in SQL on the three engines, so a condition with a null column value matches nothing; `IsNull` and `IsNotNull` are the tests for null. The architecture review ruled on 2026-12-02 that these two operators are in the contract now: `sc-cron` selects its active rows by a null ended time (REQ-CRON-0022), and no column repeats that state. The delete on the transaction handle is in REQ-STO-0003. `Filter`, `Condition` and `Order` have no public field and are built through functions, so wave 1 adds `OR` and further order columns as new functions without changing the signature of `read_where`. The consumer's create statements choose the column type on each engine (ADR-RUN-0024); the adapter binds an `i64`, an `f64`, a string or bytes. Byte order for text and a fixed place for null make one result on the three engines: SQLite does this by default. The Postgres and MySQL adapters add a collation and state the null order in their SQL: the Postgres adapter writes `NULLS FIRST` for an ascending order and `NULLS LAST` for a descending order, because the Postgres default is the reverse; MySQL has no such clause, so its adapter puts an order term on `IS NULL` before the order column. Neither adapter relies on an engine default. The 1,000-value bound is under the smallest statement-parameter limit of the three engines (32,766 on SQLite). SQLite stores a real that is not a number as null and the server engines do not, so such a value is refused on every engine. What a condition returns when its column value has another type than the stored column is not specified, and the conformance suite does not test it. The transaction handle's type is recorded in REQ-STO-0003: the two transaction-handle statements of this record and their acceptance test are not met by the first contract and SQLite work (run-0m42.1, run-0m42.2) and are met by the typed-transaction work (run-0m42.7).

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
- [ ] A unit test built with the feature `blocking` calls the three blocking methods and asserts the results of the async methods for the same rows.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
