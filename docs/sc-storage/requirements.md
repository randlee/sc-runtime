# sc-storage Requirements

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg): the minimal set that traces to the PRD. Decision: ADR-RUN-0023 in `docs/architecture.md`. Record numbers REQ-STO-0008 to REQ-STO-0011 are not used.

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. A key is the ordered list of the values of a row's key columns; its Rust type is `&[StorageValue]` (REQ-STO-0002). `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). A row description is what a row type states through `StorageRow`: its table, its columns and its key columns. A row description is valid when it names at least one key column, names no column twice, and names every key column among its columns. The `STO.KEY_MISMATCH` error is the `StorageError` with the code `STO.KEY_MISMATCH`, the kind `Other` and `retryable()` false. The `STO.INVALID_ROW_TYPE` error is the `StorageError` with the code `STO.INVALID_ROW_TYPE`, the kind `Other` and `retryable()` false. A public function is a function that another crate can call. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. The conformance feature is the cargo feature `conformance` of `sc-storage`, which holds test functions (REQ-STO-0006).

**MUST statements:**

- The `sc-storage` crate MUST export the async trait `Storage<T>`.
- `Storage<T>::read` MUST return the stored row of type `T` that has the given key.
- `Storage<T>::read` MUST return `None` when no stored row has the given key.
- `Storage<T>::read_all` MUST return every stored row of type `T`.
- `Storage<T>::write` MUST store one row of type `T`.
- `Storage<T>::write` MUST replace the stored row that has the same key.
- The error type of every method of `Storage<T>` MUST be `StorageError`.
- A call whose key holds another number of values than the row type has key columns MUST return the `STO.KEY_MISMATCH` error.
- A call for a row type whose row description is not valid MUST return the `STO.INVALID_ROW_TYPE` error.

**MUST NOT statements:**

- A public function of `sc-storage` that is not behind the conformance feature MUST NOT panic.

### Rationale

PRD-STO-1: "`Storage<T>` would allow reading or writing T to a database." PRD-ENG-8 requires a typed result and no panic. The PRD (section 9) leaves the exact method set open, so this record holds reading and writing only; a method beyond these is added by amending this record after the owner decides.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` exports `Storage<T>` with `read`, `read_all` and `write`.
- [ ] A unit test per adapter writes a row, reads it by key, reads a missing key, writes the same key again and reads all rows.
- [ ] A unit test passes a key of one value for a row type with two key columns and asserts the `STO.KEY_MISMATCH` error.
- [ ] A unit test defines a row type whose key column is not among its columns and asserts the `STO.INVALID_ROW_TYPE` error.

## REQ-STO-0002: A row type describes its own table

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. An adapter crate is `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx`. A column value is a value of the enum `StorageValue`. The value variants are five: null, an `i64` integer, an `f64` real, a `String` text and a `Vec<u8>` blob. `#[non_exhaustive]` is the Rust attribute that lets a later release add a variant or a field without breaking a caller. A name is quoted when it is written between the engine's identifier quote characters with every quote character inside it doubled.

**MUST statements:**

- A row type MUST name its table through `StorageRow`.
- A row type MUST name its key columns through `StorageRow`.
- A row type MUST name the order of its key columns through `StorageRow`.
- A row type MUST list its columns through `StorageRow`.
- A row type MUST encode itself to column values through `StorageRow`.
- A row type MUST decode itself from column values through `StorageRow`.
- `sc-storage` MUST define the enum `StorageValue`.
- `StorageValue` MUST have one variant for each value variant.
- `StorageValue` MUST be marked `#[non_exhaustive]`.
- An adapter crate MUST quote every table name that it places in SQL.
- An adapter crate MUST quote every column name that it places in SQL.
- An adapter crate MUST pass every column value as a parameter of the SQL statement.

**MUST NOT statements:**

- A method of `Storage<T>` MUST NOT take SQL text as an argument.

### Rationale

`Storage<T>` (PRD-STO-1) cannot read or write a row without knowing the row's table, key and columns, and one row description must serve every engine (PRD-STO-2). The PRD (section 9) leaves open how `T` maps to a table and who owns migrations; this record states only what the trait needs to work and says nothing about creating or changing a table.

### Success Criteria

**Acceptance Criteria:**

- [ ] `crates/sc-storage/src/lib.rs` exports `StorageRow` with the table, key columns, columns, encode and decode items, and `StorageValue`.
- [ ] A unit test per adapter stores a row whose text value contains a quote character and reads the same value back.
- [ ] A unit test per adapter stores a row of a row type whose table name contains a quote character and reads it back.

## REQ-STO-0003: Several row operations run as one atomic transaction

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. A row type is a Rust type that implements `StorageRow`. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). A producer is the caller's function that returns the future of one transaction run. A producer run is one call of the producer together with the future that the call returns. `R` is the type of the value that a successful producer run returns. The transaction handle is the value that an adapter passes to the producer. A row operation is one call of a method of the transaction handle. A retry is a further producer run that an adapter starts inside one `AtomicStorage::transaction` call. A conflict is a `StorageError` of the kind `Conflict` that a producer run or the commit of a producer run returned. `TransactionSpec` is the struct of `sc-storage` that a caller passes to `AtomicStorage::transaction`. A kind is a variant of the enum `StorageErrorKind` of `sc-storage` (REQ-STO-0004). `#[non_exhaustive]` is the Rust attribute that lets a later release add a variant or a field without breaking a caller. `Send` is the Rust marker trait of a value that may move to another thread. The producer bound is `for<'a> FnMut(&'a mut Transaction<'_>) -> Pin<Box<dyn Future<Output = Result<R, StorageError>> + Send + 'a>>`: the Rust bound of a function that can be called more than once, takes a `&mut Transaction`, and returns a boxed `Send` future that may borrow for the lifetime `'a`.

**MUST statements:**

- `AtomicStorage::transaction(spec, producer)` MUST commit every row operation of one producer run together.
- `AtomicStorage::transaction(spec, producer)` MUST discard every row operation of a producer run that returns an error.
- `AtomicStorage::transaction` MUST return the value of the producer run that it committed.
- `sc-storage` MUST define the struct `Transaction` as the transaction handle.
- An adapter MUST pass the transaction handle to the producer as `&mut Transaction`.
- `Transaction` MUST provide `read` for any row type.
- `Transaction` MUST provide `write` for any row type.
- `AtomicStorage::transaction` MUST accept as its producer any `Send` value that meets the producer bound.
- An adapter MUST call the producer again to start each retry.
- Every retry MUST follow a conflict.
- `TransactionSpec` MUST carry the name of the transaction.
- `TransactionSpec` MUST be marked `#[non_exhaustive]`.

### Rationale

PRD-STO-6: "several row operations as a single atomic unit". PRD-STO-7 prefers a transaction future; its requirements and analyzer are open (PRD section 9) and are not recorded here. PRD-STO-8: "an atomic transaction w/ custom retry logic": a fresh future per retry and a non-exhaustive spec leave room for it. The owner approved the handle's type and the producer's bound on 2026-12-03. How an adapter drives the handle is design and is in ADR-RUN-0023.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter runs a transaction that writes two row types and then fails, and reads neither row afterwards.
- [ ] A unit test per adapter runs a transaction that writes two row types and succeeds, and reads both rows afterwards.
- [ ] A unit test per adapter runs a transaction whose producer returns a value and asserts that `AtomicStorage::transaction` returns that value.
- [ ] A unit test per adapter runs a transaction whose producer returns a `StorageError` of the kind `Other` and asserts that the producer ran once.
- [ ] The declaration of `TransactionSpec` in `crates/sc-storage/src` is marked `#[non_exhaustive]`.

## REQ-STO-0004: Storage failures are StorageError values

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A stable code is a string that keeps its value across releases of `sc-storage`. `StorageErrorKind` is the enum of `sc-storage` that classifies a `StorageError` in the same way on every engine. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. A serialization failure is the engine's report that a transaction must be run again. `#[non_exhaustive]` is the Rust attribute that lets a later release add a variant or a field without breaking a caller. The engine is the database engine that an adapter serves: SQLite, PostgreSQL or MySQL. A constraint is a rule of a table's definition that the engine enforces on a write, such as a unique key. A deadline is a time limit that an adapter sets on an operation. The caller's next step is one sentence that tells the caller what to do after the error. The engine's error is the error value that the engine's client library returned.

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

A caller decides on the kind, the code and the retry flag without reading message text (PRD-ENG-8, ADR-RUN-0006). The kind is the same on every engine (PRD-STO-2); a code may name its adapter. The MUST lines are unchanged from version 0.1.0; definitions were added.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per adapter forces a constraint failure and asserts the kind, the code, the retry flag and a non-empty source.
- [ ] A unit test per adapter forces a deadline and asserts the kind `Timeout`.
- [ ] A test per adapter reads a row type from a table that lacks one of its columns and asserts the kind `SchemaMismatch`.
- [ ] A unit test per adapter maps the engine's results for a full database and for a read-only database to the kind `Unavailable`.

## REQ-STO-0005: One storage trait per cargo feature: async and blocking

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. `BlockingStorage<T>` is the trait of `sc-storage` whose methods read and write stored rows of the row type `T` without an `async fn`. The async folder of `sc-storage` is its directory `src/async_impl/`. The blocking folder of `sc-storage` is its directory `src/blocking/`. An async item is a trait that has an `async fn`, an implementation of such a trait, or an `async fn`. A blocking item is a trait whose methods read or write stored rows without an `async fn`, or an implementation of such a trait. The async build is a build of `sc-storage` with its cargo feature `async`; the blocking build is a build with its cargo feature `blocking`. An async runtime entry is a call of `block_on` or of `spawn_blocking`.

**MUST statements:**

- The async build MUST export `Storage<T>`.
- The blocking build MUST export `BlockingStorage<T>`.
- The default features of `sc-storage` MUST be `async` alone.
- Every async item of `sc-storage` MUST be defined in the async folder of `sc-storage`.
- Every blocking item of `sc-storage` MUST be defined in the blocking folder of `sc-storage`.

**MUST NOT statements:**

- A build of `sc-storage` without its cargo feature `async` MUST NOT export `Storage<T>`.
- A build of `sc-storage` without its cargo feature `blocking` MUST NOT export `BlockingStorage<T>`.
- The async folder of `sc-storage` MUST NOT name a blocking item.
- The blocking folder of `sc-storage` MUST NOT name an async item.
- The blocking folder of `sc-storage` MUST NOT hold an async runtime entry.

### Rationale

Owner, 4 Dec 2026: "async and sync are 2 different implementations. Use trait associated with feature flag used." A consumer enables one feature and uses that feature's trait. The two are separate implementations and neither wraps the other, which keeps PRD-ENG-2 (no sync-over-async). Async stays the default (PRD-ENG-1). Both traits and both features exist on develop; this record keeps them. Version 0.2.0 of this draft forbade the blocking trait; that is withdrawn.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-storage` exits 0 with the default features.
- [ ] `cargo check -p sc-storage --no-default-features --features blocking` exits 0.
- [ ] `rg 'async fn|impl Future' crates/sc-storage/src --glob '!**/async_impl/**'` prints nothing.
- [ ] `rg 'block_on|spawn_blocking|async_impl' crates/sc-storage/src/blocking` prints nothing.

## REQ-STO-0006: One conformance suite for every engine

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter crate is `sc-runtime-db-sqlite` or `sc-runtime-db-sqlx`. The conformance suite is the set of generic test functions, written against `Storage<T>` and `AtomicStorage` alone, that the acceptance criteria of REQ-STO-0001 to REQ-STO-0004 name per adapter. The cargo tree of `sc-storage` is the output of `cargo tree -p sc-storage -e normal --prefix none`.

**MUST statements:**

- `sc-storage` MUST hold the conformance suite behind its cargo feature `conformance`.
- The default features of `sc-storage` MUST leave the cargo feature `conformance` off.
- Each adapter crate MUST run the conformance suite from its tests.
- The conformance suite MUST hold every test that an acceptance criterion of REQ-STO-0001 to REQ-STO-0004 names per adapter.

**MUST NOT statements:**

- The cargo tree of `sc-storage` MUST NOT list `rusqlite`.
- The cargo tree of `sc-storage` MUST NOT list `sqlx-core`.
- The cargo tree of `sc-storage` MUST NOT list another crate of this workspace.

### Rationale

PRD-STO-2: "I want sqlite/postgres/sql to be interchangeable behind traits". One suite that every engine passes is the proof that they are interchangeable. The contract crate sits below every adapter and every consumer, so it links no database client. Which crate implements the traits on which engine is recorded with that crate (REQ-DBSQ-0022, REQ-DBSX-0001).

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite passes with SQLite, with PostgreSQL and with MySQL.
- [ ] `rg conformance crates/sc-runtime-db-sqlite/tests crates/sc-runtime-db-sqlx/tests` prints a call of the suite in each crate.
- [ ] The cargo tree of `sc-storage` contains none of the three names.

## REQ-STO-0007: The blocking traits are twins of the async traits

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. A row type is a Rust type that implements `StorageRow`. The blocking build is a build of `sc-storage` with its cargo feature `blocking`. The async traits are `Storage<T>` (REQ-STO-0001), `StorageQuery<T>` (REQ-STO-0012) and `AtomicStorage` (REQ-STO-0003). The blocking traits are `BlockingStorage<T>`, `BlockingStorageQuery<T>` and `BlockingAtomicStorage`; each is the twin of the async trait in the same position of that list. The twin of an async method is a method of the same name and the same parameters that is not an `async fn` and returns the method's result directly. `BlockingTransaction` is the struct that a blocking adapter passes to the producer of `BlockingAtomicStorage::transaction`; it is the twin of `Transaction`. A blocking producer is a value of the Rust bound `FnMut(&mut BlockingTransaction<'_>) -> Result<R, StorageError>`. A blocking adapter is a type that implements the blocking traits for one database engine. The conformance suite is the set of test functions that `sc-storage` holds behind its cargo feature `conformance` (REQ-STO-0006).

**MUST statements:**

- The blocking build MUST export `BlockingStorageQuery<T>`.
- The blocking build MUST export `BlockingAtomicStorage`.
- The blocking build MUST export `BlockingTransaction`.
- Each blocking trait MUST have the twin of every method of its async trait.
- `BlockingTransaction` MUST have the twin of every method of `Transaction`.
- Every type that implements `BlockingStorageQuery<T>` MUST implement `BlockingStorage<T>`.
- `BlockingAtomicStorage::transaction` MUST accept any blocking producer.
- A MUST statement of REQ-STO-0001, REQ-STO-0003 or REQ-STO-0012 about a method MUST hold for the twin of that method on a blocking adapter.
- The conformance suite MUST hold a blocking form of each of its tests.

**MUST NOT statements:**

- A blocking trait MUST NOT have a method that is not a twin.

### Rationale

Owner, 4 Dec 2026: "I would split sync and async as separate traits (feature flagged)." A consumer that has no async runtime gets the same contract as one that has. The two sets are separate code in separate folders (REQ-STO-0005). Stating the blocking set as twins keeps one statement of behaviour for both.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-storage --no-default-features --features blocking` exits 0.
- [ ] The blocking conformance tests pass on each blocking adapter.

## REQ-STO-0012: An extension trait for a filtered read, a count and a delete by key

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. `#[non_exhaustive]` is the Rust attribute that lets a later release add a variant or a field without breaking a caller. `StorageQuery<T>` is the async extension trait of `sc-storage` over `Storage<T>`; its methods are `read_where`, `count` and `delete`. A key is the ordered list of the values of a row's key columns. A column value is a value of the enum `StorageValue` (REQ-STO-0002). A filter operator is one of `Eq`, `Lt`, `Le`, `Gt`, `Ge`, `In`, `IsNull` and `IsNotNull`. A condition is one column of the row type, one filter operator and one column value; for `In` it holds a list of column values in place of the one, and for `IsNull` and `IsNotNull` it holds no column value. A filter is a list of conditions. A row meets a filter when it meets every condition of the filter. An empty filter is a filter that has no condition. A null condition is a condition whose column value is null. An empty-list condition is a condition with the operator `In` and a list of no column values. An order is one column of the row type and a direction, ascending or descending. The order column is that column. A limit is the largest number of rows that one `read_where` call returns. The arguments of a `read_where` call are one filter, one order and one limit. Rows are sorted by an order when their values in the order column follow the direction of the order. A tie is a group of returned rows whose values in the order column are equal. Ascending key order is the order of keys compared column by column, the first key column first. A null row of a condition or of an order is a row whose value in the column of that condition or order is null. The transaction handle is the `Transaction` that an adapter passes to the producer (REQ-STO-0003). The `STO.UNKNOWN_COLUMN` error is the `StorageError` with the code `STO.UNKNOWN_COLUMN`, the kind `Other` and `retryable()` false. An unknown column is a column that the row type does not list. The byte order of two text column values is the order of their UTF-8 bytes.

**MUST statements:**

- `sc-storage` MUST export the trait `StorageQuery<T>`.
- Every type that implements `StorageQuery<T>` MUST implement `Storage<T>`.
- Each adapter MUST implement `StorageQuery<T>` for every row type.
- `StorageQuery<T>::read_where` MUST return only rows that meet its filter.
- `StorageQuery<T>::read_where` MUST return rows that are sorted by its order.
- `StorageQuery<T>::read_where` MUST return the rows of a tie in ascending key order.
- `StorageQuery<T>::read_where` MUST return no more rows than its limit.
- `StorageQuery<T>::count` MUST return the number of stored rows of type `T` that meet its filter.
- `StorageQuery<T>::delete` MUST remove the stored row of type `T` that has the given key.
- `StorageQuery<T>::delete` MUST return whether it removed a row.
- `sc-storage` MUST define the enum `FilterOperator` with one variant for each filter operator.
- `FilterOperator` MUST be marked `#[non_exhaustive]`.
- Every row MUST meet an empty filter.
- A condition with the operator `IsNull` MUST be met by every null row of that condition.
- A condition with the operator `IsNotNull` MUST be met by every row that is not a null row of that condition.
- A call whose filter names an unknown column MUST return the `STO.UNKNOWN_COLUMN` error.
- A call whose order names an unknown column MUST return the `STO.UNKNOWN_COLUMN` error.
- An adapter MUST compare two text column values by their byte order.
- An adapter MUST sort text column values by their byte order.
- In an ascending order, every null row of the order MUST come before every other row.
- In a descending order, every null row of the order MUST come after every other row.
- The transaction handle MUST provide `read_where` for any row type.
- The transaction handle MUST provide `count` for any row type.
- The transaction handle MUST provide `delete` for any row type.

**MUST NOT statements:**

- A null row of a condition with the operator `IsNotNull` MUST NOT meet that condition.
- A row that is not a null row of a condition with the operator `IsNull` MUST NOT meet that condition.
- A row MUST NOT meet a null condition.
- A row MUST NOT meet an empty-list condition.

### Rationale

Owner, 4 Dec 2026, on the base having no delete, filter or count: "Add to plan". PRD-STO-1 keeps the base to reading and writing `T`, and PRD-STO-5 puts more in an extension over the base, so these three methods are a second trait and not methods of `Storage<T>`. Named consumers: sc-cron lists its active schedules, pages them and looks one up by name; an application removes a row. Version 0.1.0 also capped a filter at 1,000 values, rejected a real value that is not a number and fixed the limit's Rust type; those are left to the implementer. The filter is a list of conditions that all hold; there is no `or`, no join and no partial update.

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite holds a test for each MUST statement of this record and passes on each adapter.
- [ ] A unit test asserts the code, the kind and `retryable()` of the `STO.UNKNOWN_COLUMN` error.
