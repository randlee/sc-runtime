# sc-storage Requirements

**Status:** Proposed. Decision: [ADR-RUN-0023](../architecture.md). Nothing here binds until that record is Active.

<!-- run-gh3i draft: proposed records below -->

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. A key is the value of a row's key column. A statement about a signature is verified by reading `crates/sc-storage/src/lib.rs`; a statement about what a method returns is verified by a unit test. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `StorageError` is the error type of `sc-storage`.

**MUST statements:**

- The `sc-storage` crate MUST export the async trait `Storage<T>`.
- `Storage<T>::read` MUST return the stored row of type `T` that has the given key.
- `Storage<T>::read` MUST return `None` when no stored row has the given key.
- `Storage<T>::read_all` MUST return every stored row of type `T`.
- `Storage<T>::write` MUST store one row of type `T`.
- `Storage<T>::write` MUST replace the stored row that has the same key.
- The error type of every method of `Storage<T>` MUST be `StorageError`.

**MUST NOT statements:**

- A public function of `sc-storage` MUST NOT panic.

### Rationale

PRD-STO-1 states the contract: `Storage<T>` reads and writes `T`. PRD-ENG-8 requires typed results and no panic on a public path. Replacement on the same key keeps the rule of ADR-RUN-0307. This record carries the item set of open question Q2 of ADR-RUN-0023 and is provisional until that question is answered.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` declares `Storage<T>` with `read`, `read_all` and `write`.
- [ ] A unit test per adapter writes a row, reads it by key, reads a missing key, writes the same key again and reads all rows.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0307

## REQ-STO-0002: A row type describes its own table

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. An adapter crate is `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx`. A consumer is a crate that defines a row type. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`.

**MUST statements:**

- A row type MUST name its table through `StorageRow`.
- A row type MUST name its key column through `StorageRow`.
- A row type MUST list its columns through `StorageRow`.
- A row type MUST encode itself to column values through `StorageRow`.
- A row type MUST decode itself from column values through `StorageRow`.
- An adapter crate MUST quote every table identifier that it places in SQL.
- An adapter crate MUST quote every column identifier that it places in SQL.
- An adapter crate MUST bind every row value as a statement parameter.

**MUST NOT statements:**

- A method of `Storage<T>` MUST NOT take SQL text as an argument.
- `sc-storage` MUST NOT define a row type.
- An adapter crate MUST NOT define a row type outside its tests.

### Rationale

Consumer tables stay out of the engines, so one engine serves every consumer and a consumer changes engine without changing its row code (PRD-STO-2, PRD-STO-5). Who creates a consumer's table is open question Q1 of ADR-RUN-0023.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` declares `StorageRow` with the table, key column, columns, encode and decode items.
- [ ] `rg 'impl StorageRow for' crates/sc-storage/src crates/sc-runtime-db-sqlite/src crates/sc-runtime-db-sqlx/src` prints no line outside a `#[cfg(test)]` module.
- [ ] A unit test per adapter stores a row whose text value contains a quote character and reads the same value back.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-STO-0003: Several row operations run as one atomic transaction

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A producer is the caller's function that returns the future of one transaction run. A transaction handle is the value the adapter passes to the producer. A statement about what `transaction` does is verified by a unit test. `TransactionSpec` is the struct of `sc-storage` that a caller passes to `AtomicStorage::transaction`. A row type is a Rust type that implements `StorageRow`. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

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

### Rationale

PRD-STO-6 requires several row operations as one atomic unit, and PRD-STO-7 prefers a transaction future. A fresh future per retry and a non-exhaustive spec leave room for a transaction's own retry logic (PRD-STO-8). This record carries the item set of open question Q2 of ADR-RUN-0023 and is provisional until that question is answered.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter runs a transaction that writes two row types and then fails, and reads neither row afterwards.
- [ ] A unit test per adapter runs a transaction that writes two row types and succeeds, and reads both rows afterwards.
- [ ] A test on each server engine runs two producers: the first reads key A and key B and inserts A when B is absent, the second reads both and inserts B when A is absent; each producer signals after its reads and waits for the other's signal before its insert on its first run; the test reads exactly one of A and B after both end.
- [ ] On SQLite the first producer signals after its reads and waits for a signal from the test; the second producer is started after that signal with a shortened deadline option and returns the kind `Timeout`; the test then releases the first producer and reads A and not B after it commits.
- [ ] `crates/sc-storage/src/lib.rs` marks `TransactionSpec` `#[non_exhaustive]`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-STO-0004: Storage failures are StorageError values

**Status:** Proposed  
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
- An adapter MUST return the kind `Other` for a failure that fits none of the kinds `Constraint`, `Timeout`, `Closed` and `Conflict`.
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

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: Sync-over-async is a blocking function that drives a future to completion with `block_on`. The async folder of a crate is its directory `src/async_impl/`. The blocking folder of a crate is its directory `src/blocking/`. An async item is a trait that has an `async fn`, an implementation of such a trait, or an `async fn`. A blocking item is `BlockingStorage<T>`, an implementation of it, or `SqliteWriter`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`.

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

The owner ruled on 2026-12-02 that the async and blocking code sit in separate folders, that a crate compiles with both features together, and that the layout copies reqwest: async by default, `blocking` as a module behind a feature of that name. sc-runtime is a Tokio application (PRD-ENG-1), so async is the default. The blocking contract keeps the existing blocking writer usable and is never sync-over-async (PRD-ENG-2).

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-storage` exits 0 with the default features, with `--no-default-features --features blocking`, and with `--features async,blocking`.
- [ ] `rg block_on` over every `impl BlockingStorage` item prints nothing.
- [ ] `rg async_impl crates/sc-storage/src/blocking` prints nothing.
- [ ] `rg 'crate::blocking' crates/sc-storage/src/async_impl` prints nothing.
- [ ] `rg 'async fn' crates/sc-storage/src --glob '!async_impl/**'` prints nothing.
- [ ] `rg 'BlockingStorage' crates/sc-storage/src --glob '!blocking/**' --glob '!lib.rs'` prints nothing.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0007

## REQ-STO-0006: One storage contract for SQLite, Postgres and MySQL

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The cargo tree of a crate is the output of `cargo tree -p <crate> -e normal --prefix none`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A row type is a Rust type that implements `StorageRow`. `sc-runtime-db-sqlite` is the workspace crate that implements the storage traits on SQLite. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library.

**MUST statements:**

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

PRD-STO-2: SQLite, Postgres and MySQL are interchangeable behind the storage trait. The contract crate sits below every adapter and every consumer (ADR-RUN-0022 decision 2).

### Success Criteria

**Acceptance Criteria:**

- [ ] One generic test function, written against `Storage<T>` and `AtomicStorage` alone, passes with each of the three engines.
- [ ] The cargo tree of `sc-storage` contains none of the three names.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0022
