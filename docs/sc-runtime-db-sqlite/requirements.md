# sc-runtime-db-sqlite Requirements

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg): the minimal set that traces to the PRD. Decision: ADR-RUN-0023 in `docs/architecture.md`. The crate's code is a copy of atm-core's SQLite storage at commit `08db61f4`; where this file is silent, the copied code is the reference and stays as copied. Records REQ-DBSQ-0001 to REQ-DBSQ-0005 (release 0.4.0) are superseded by the records below, and the numbers REQ-DBSQ-0006 to REQ-DBSQ-0019 and REQ-DBSQ-0029 are not used. A test path in this file is relative to `crates/sc-runtime-db-sqlite/`.

## REQ-DBSQ-0020: Workspace member and dependencies

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The manifest is the file `crates/sc-runtime-db-sqlite/Cargo.toml`. `sc-storage` is the workspace crate that defines the storage traits. The workspace is the cargo workspace of this repository. `rusqlite` is the SQLite client crate. An allowed dependency is one of `sc-storage`, `rusqlite`, `tokio`, `tracing` and `sc-lint-attributes`. The dependency table is the `[dependencies]` table of the manifest, which lists the crates that the crate links in a normal build.

**MUST statements:**

- `crates/sc-runtime-db-sqlite` MUST be a member of the workspace.
- The manifest MUST enable the `bundled` feature of `rusqlite`.
- The dependency table MUST list every allowed dependency.

**MUST NOT statements:**

- The dependency table MUST NOT list a crate that is not an allowed dependency.

### Rationale

The crate is the SQLite implementation of the storage traits (PRD section 10, line 5), so `sc-storage` is its one workspace dependency. The `bundled` feature builds SQLite into the crate. Which crates may not appear in its tree is enforced by the boundary manifests of REQ-RUN-0005 and is not repeated here.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata` lists `sc-runtime-db-sqlite` as a workspace member.
- [ ] The `[dependencies]` table of the manifest holds the five names and no other, and `rusqlite` lists the feature `bundled`.

## REQ-DBSQ-0021: Public surface

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A public item is an item that another crate can name. `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). An observer is a value of the type `Arc<dyn SqliteObservability>`. `Clone` and `Default` are the Rust standard traits of those names. A named item is a struct, a trait, an enum or a function that a MUST statement of this record names.

**MUST statements:**

- The crate MUST export the struct `SharedDb`.
- `SharedDb` MUST implement `Clone`.
- The first parameter of `SharedDb::new` MUST be the path of the database file.
- The second parameter of `SharedDb::new` MUST be an observer.
- The third parameter of `SharedDb::new` MUST be a `SharedReadPoolConfig`.
- `SharedDb::new` MUST return `Result<SharedDb, StorageError>`.
- The parameter of `SharedDb::open_in_memory_with_observability` MUST be an observer.
- `SharedDb::open_in_memory_with_observability` MUST return `Result<SharedDb, StorageError>`.
- The crate MUST export the struct `SharedReadPoolConfig`.
- `SharedReadPoolConfig` MUST implement `Default`.
- The crate MUST export the trait `SqliteObservability`.
- The crate MUST export the struct `SqliteObservabilityEvent`.
- The crate MUST export the enum `SqliteObservabilityOutcome`.

**MUST NOT statements:**

- The crate MUST NOT export a public item that is not a named item.

### Rationale

PRD-STO-4: "atm-core's API shape is not a requirement". The surface is the copied handle with its two constructors, its pool configuration and its observer, and nothing else, so every further public item needs a record. The record no longer names a cargo feature: version 0.1.0 both forbade one and required one.

### Success Criteria

**Acceptance Criteria:**

- [ ] `src/lib.rs` exports the items this record names and no other public item.
- [ ] A unit test opens a `SharedDb` with each constructor and clones it.

## REQ-DBSQ-0022: Storage<T> and AtomicStorage on SQLite

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A row type is a Rust type that implements `StorageRow`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. `SharedDb` is the handle type of `sc-runtime-db-sqlite`. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. The conformance suite is the set of test functions that `sc-storage` holds behind its cargo feature `conformance` (REQ-STO-0006). A file database is a `SharedDb` that `SharedDb::new` opened. `BlockingStorage<T>`, `BlockingStorageQuery<T>` and `BlockingAtomicStorage` are the blocking traits of `sc-storage` (REQ-STO-0005, REQ-STO-0007). A blocking implementation is the implementation of one blocking trait by `SharedDb`. The blocking conformance suite is the set of blocking test functions that `sc-storage` holds behind its cargo feature `conformance` (REQ-STO-0007). The async build is a build of `sc-runtime-db-sqlite` with its cargo feature `async`; the blocking build is a build with its cargo feature `blocking`. The blocking calls of the copied code are its functions that wait on the calling thread for the writer thread or a reader worker.

**MUST statements:**

- In the async build `SharedDb` MUST implement `Storage<T>` for every row type.
- In the async build `SharedDb` MUST implement `AtomicStorage`.
- In the blocking build `SharedDb` MUST implement `BlockingStorage<T>` for every row type.
- In the blocking build `SharedDb` MUST implement `BlockingStorageQuery<T>` for every row type.
- In the blocking build `SharedDb` MUST implement `BlockingAtomicStorage`.
- Each blocking implementation MUST reach the database through the blocking calls of the copied code.
- The tests of the crate MUST run the blocking conformance suite against a file database.
- The default features of `sc-runtime-db-sqlite` MUST be `async` alone.
- The tests of the crate MUST run the conformance suite against a file database.

**MUST NOT statements:**

- `Storage<T>::write` MUST NOT store a row for a call that returns an error of `sc-storage`.

### Rationale

PRD-STO-1 and PRD-STO-2: the copied writer becomes usable through the storage traits. Owner, 4 Dec 2026: "async and sync are 2 different implementations. Use trait associated with feature flag used." The copied code has a blocking call and an async call for a write and for a read, so each trait sits on its own calls and neither wraps the other. What each method returns is recorded with the traits (REQ-STO-0001, REQ-STO-0003) and tested by the suite (REQ-STO-0006).

### Success Criteria

**Acceptance Criteria:**

- [ ] `tests/conformance.rs` calls the conformance suite with a `SharedDb` on a file in a temporary directory, and it passes.
- [ ] `cargo test -p sc-runtime-db-sqlite --no-default-features --features blocking` passes a test that writes a row and reads it back through `BlockingStorage<T>`.

## REQ-DBSQ-0023: Writes run in batches and are answered after the commit

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A write request is one `Storage<T>::write` call on a `SharedDb`. The write connection is the one SQLite connection of a `SharedDb` that changes rows. `SharedDb` is the handle type of `sc-runtime-db-sqlite`. The writer thread is the thread of a `SharedDb` that owns the write connection. A batch is the list of write requests that the writer thread runs in one SQLite transaction. A member is one write request of a batch. `BEGIN IMMEDIATE` is the SQLite statement that starts a transaction and takes the write lock at once. The statement of a member is the SQL statement that the writer thread runs for that write request.

**MUST statements:**

- A `SharedDb` MUST open one write connection.
- The writer thread MUST run each batch in one `BEGIN IMMEDIATE` transaction.
- The writer thread MUST send the reply of each member after the commit of the batch.
- The writer thread MUST reply to a member whose statement fails with that member's error.
- The writer thread MUST reply with an error to each member whose statement succeeded in a batch whose commit failed.

### Rationale

PRD-STO-3: the writer is the atm-core design, "async channel input, transaction batching". One commit acknowledges every write that arrived together, and no caller sees success before its row is durable. Channel capacity, batch budget and savepoints are the copied code's and are not restated, so that this file is not a second source for them.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test submits several write requests that the writer thread collects into one batch and asserts one commit.
- [ ] A unit test submits a batch in which one member violates a constraint and asserts that member's error and the stored rows of the other members.
- [ ] A unit test makes the commit of a batch fail and asserts an error for every member.

## REQ-DBSQ-0024: A write request ends at a deadline or with a typed error

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A write request is one `Storage<T>::write` call on a `SharedDb`. `SharedDb` is the handle type of `sc-runtime-db-sqlite`. The write channel is the bounded channel that carries write requests to the writer thread. The admission deadline is the longest time a write request waits for room in the write channel. The reply deadline is the longest time a write request waits for its reply after the write channel accepted it. The `DBSQ.QUEUE_FULL` error is the `StorageError` with the code `DBSQ.QUEUE_FULL`, the kind `Timeout` and `retryable()` true. The `DBSQ.DEADLINE_EXCEEDED` error is the `StorageError` with the code `DBSQ.DEADLINE_EXCEEDED`, the kind `Timeout` and `retryable()` false. The `DBSQ.CHANNEL_CLOSED` error is the `StorageError` with the code `DBSQ.CHANNEL_CLOSED`, the kind `Closed` and `retryable()` false.

**MUST statements:**

- The admission deadline MUST be 10 seconds.
- The reply deadline MUST be 10 seconds.
- A write request that reaches the admission deadline MUST return the `DBSQ.QUEUE_FULL` error.
- A write request that reaches the reply deadline MUST return the `DBSQ.DEADLINE_EXCEEDED` error.
- A write request that finds the write channel closed MUST return the `DBSQ.CHANNEL_CLOSED` error.
- A `SharedDb` MUST accept a later write request after an earlier one reached the reply deadline.

### Rationale

PRD-ENG-8: a caller gets a typed result and never waits without bound. After the reply deadline the outcome is unknown, because the writer may still commit the request, so that error is not retryable. The two deadlines are the copied code's values.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test fills the write channel, shortens the admission deadline through a test-only constructor and asserts the `DBSQ.QUEUE_FULL` error.
- [ ] A unit test holds the writer thread, shortens the reply deadline through a test-only constructor, asserts the `DBSQ.DEADLINE_EXCEEDED` error, releases the writer thread and asserts that a later write request returns `Ok`.
- [ ] A unit test closes the write channel and asserts the `DBSQ.CHANNEL_CLOSED` error.

## REQ-DBSQ-0025: A transaction runs on the write connection and commits before its reply

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `SharedDb` is the handle type of `sc-runtime-db-sqlite`. The write connection is the one SQLite connection of a `SharedDb` that changes rows. A write request is one `Storage<T>::write` call on a `SharedDb`. A transaction call is one `AtomicStorage::transaction` call on a `SharedDb`. A producer is the caller's function that returns the future of a transaction call. The run deadline is the longest time a transaction call runs after it was admitted; it is 10 seconds. The `DBSQ.COMMIT` error is the `StorageError` with the code `DBSQ.COMMIT` and `retryable()` false. The `DBSQ.DEADLINE_EXCEEDED` error is the `StorageError` of that name of REQ-DBSQ-0024. `BEGIN IMMEDIATE` is the SQLite statement that starts a transaction and takes the write lock at once. A row operation is one call of a method of the transaction handle that the producer receives (REQ-STO-0003). The future of a transaction call is the value that `AtomicStorage::transaction` returns to its caller.

**MUST statements:**

- A transaction call MUST run its row operations on the write connection.
- A transaction call MUST run its row operations in one `BEGIN IMMEDIATE` transaction.
- A transaction call MUST return its reply after the commit of its SQLite transaction.
- A transaction call whose commit fails MUST return the `DBSQ.COMMIT` error.
- A transaction call whose future is dropped before its commit starts MUST roll back its row operations.
- A transaction call whose producer panics MUST roll back its row operations.
- A transaction call that reaches the run deadline MUST return the `DBSQ.DEADLINE_EXCEEDED` error.
- A `SharedDb` MUST accept a write request after a transaction call ended by a drop, a panic or a deadline.

**MUST NOT statements:**

- A transaction call MUST NOT call its producer more than once.

### Rationale

PRD-STO-6: "We should be able to define a bundled transaction as a default function for SQLite or sql." SQLite has one writer, so a transaction and the writer batches take turns on the write connection. SQLite reports no serialization failure, so this adapter has no retry (REQ-STO-0003). Which thread runs the row operations is design and is in ADR-RUN-0023.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test runs a transaction call, drops its future before the producer returns, and reads none of its rows.
- [ ] A unit test runs a transaction call whose producer panics, reads none of its rows, and then writes a row with a write request.
- [ ] A unit test makes the commit of a transaction call fail and asserts the `DBSQ.COMMIT` error.
- [ ] A unit test holds a producer on a signal past a run deadline that a test-only constructor shortens and asserts the `DBSQ.DEADLINE_EXCEEDED` error.

## REQ-DBSQ-0026: Reads run on a pool of reader workers

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `SharedDb` is the handle type of `sc-runtime-db-sqlite`. A read request is one call of `read` or `read_all` of `Storage<T>` on a `SharedDb`. A reader worker is a thread that owns one SQLite read connection. The reader pool is the set of reader workers of one `SharedDb`. The reader request deadline is the longest time a read request waits in a queue and runs. A kind is a variant of the enum `StorageErrorKind` of `sc-storage` (REQ-STO-0004). A statement changes rows when it is an `INSERT`, an `UPDATE`, a `DELETE` or a statement that changes a table's definition.

**MUST statements:**

- A read request MUST run on a reader worker.
- The default size of the reader pool MUST be 8 reader workers.
- A read request that reaches the reader request deadline MUST return an error of the kind `Timeout`.

**MUST NOT statements:**

- A read connection MUST NOT accept a statement that changes rows.

### Rationale

PRD-STO-4: the high-performance implementation is what is brought from atm-core, and its reader pool is part of it. Reads do not wait behind the writer. Queue bounds, interruption and worker replacement are the copied code's and are not restated.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test holds one read request on a signal and asserts that a second read request returns while the first is held.
- [ ] A unit test holds a read request past a reader request deadline that the pool configuration shortens and asserts the kind `Timeout`.
- [ ] A unit test runs an `INSERT` on a read connection and asserts an error.

## REQ-DBSQ-0027: The crate sets the SQLite connection settings

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `SharedDb` is the handle type of `sc-runtime-db-sqlite`. A connection is a SQLite connection that a `SharedDb` opens. The write connection is the one SQLite connection of a `SharedDb` that changes rows. A read connection is a connection that a reader worker owns (REQ-DBSQ-0026). A file database is a `SharedDb` that `SharedDb::new` opened. The busy timeout is the time SQLite waits for a lock before it reports busy. A DML statement is a statement that reads or changes rows; a DDL statement is a statement that changes a table's definition. A constructor is `SharedDb::new` or `SharedDb::open_in_memory_with_observability`. The journal mode is the value that SQLite returns for `PRAGMA journal_mode`. `SQLITE_OPEN_READ_ONLY` is the SQLite open flag that makes a connection unable to change the database.

**MUST statements:**

- The crate MUST set the busy timeout of every connection to 2.5 seconds.
- The crate MUST set `foreign_keys = ON` on every connection.
- The crate MUST turn off double-quoted string literals in DML statements on every connection.
- The crate MUST turn off double-quoted string literals in DDL statements on every connection.
- The crate MUST set `journal_mode = WAL` on the write connection of a file database.
- A constructor MUST return an error when SQLite does not report the journal mode `wal` for a file database.
- The crate MUST open the read connections of a file database with the SQLite flag `SQLITE_OPEN_READ_ONLY`.
- The crate MUST set `query_only = ON` on every read connection.

### Rationale

PRD-STO-3 and PRD-STO-4: these are the settings of the copied connection policy, set in one place so that every `SharedDb` behaves the same. With double-quoted string literals off, a quoted name that matches no column is an error and not a string (REQ-STO-0002 requires quoted names). The MUST lines are unchanged from version 0.1.0; definitions were added.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test reads each setting back from the write connection and from a read connection of a file database.
- [ ] A unit test runs a statement with a double-quoted name that matches no column and asserts an error.

## REQ-DBSQ-0028: Failures are translated to StorageError with DBSQ codes

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `StorageError` is the error type of `sc-storage`; it has a code, a kind and `retryable()` (REQ-STO-0004). A SQLite result is the result code that SQLite reports for a failed call. A boundary error is a `StorageError` that this crate returns from a public function. An internal error is the error value of the copied code that a boundary error wraps. A caller text of a boundary error is its code, its recovery text, or the words that the crate writes into its display text; the text of a SQLite error that the crate appends is not the crate's words. A kind is a variant of the enum `StorageErrorKind` of `sc-storage` (REQ-STO-0004). A fallible public function is a function that another crate can call and that returns a `Result`. `std::error::Error::source` is the Rust standard method that returns the lower-level cause of an error. A constructor is `SharedDb::new` or `SharedDb::open_in_memory_with_observability`. `DBSQ` is the prefix of the codes of this crate; `DBSQ.OPEN` and `DBSQ.SQLITE` are two of them. A banned word is `atm`, `daemon`, `mailbox` or `message` in any letter case.

**MUST statements:**

- Every fallible public function of the crate MUST return `Result<T, StorageError>` for some type `T`.
- A constructor that fails MUST return the code `DBSQ.OPEN`.
- A statement that SQLite refused MUST return the code `DBSQ.SQLITE`.
- The kind MUST be `Timeout` for the SQLite result `SQLITE_BUSY`.
- The kind MUST be `Timeout` for the SQLite result `SQLITE_LOCKED`.
- The kind MUST be `Unavailable` for the SQLite result `SQLITE_FULL`.
- The kind MUST be `Unavailable` for the SQLite result `SQLITE_READONLY`.
- The kind MUST be `Constraint` for the SQLite result `SQLITE_CONSTRAINT`.
- The method `std::error::Error::source` of a boundary error MUST return its internal error.

**MUST NOT statements:**

- A caller text of a boundary error MUST NOT contain a banned word.

### Rationale

PRD-ENG-8. The traits fix the kinds (REQ-STO-0004), and this record fixes which SQLite result gives which kind. The copied code keeps its own error vocabulary; an application built on this crate is not atm-core, so the texts a caller reads do not name it, and the original value stays as the source for diagnosis.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test per SQLite result of this record asserts the kind.
- [ ] A unit test opens a `SharedDb` on a path that cannot be created and asserts the code `DBSQ.OPEN`.
- [ ] A unit test forces a constraint failure and asserts the code `DBSQ.SQLITE`, the kind `Constraint` and a non-empty source.
- [ ] A unit test builds a boundary error from each internal error variant and asserts that no caller text contains one of the four words.

## NFR-DBSQ-0001: SQLite write rate

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The reference is atm-core at commit `08db61f4`. The write benchmark is the storage benchmark of this repository in its single-write case: it takes the worker count, the write count per interval, the stop rule and the written values from the reference's admission-capacity harness for the target `sqlite`, and it submits each write through `Storage<T>::write` on a `SharedDb`. A run is one execution of the write benchmark against this crate and one against the reference, on the same host and the same file system. A write rate is the number of writes that returned `Ok` in a run, divided by the seconds of the run. A median is the median of the write rates of the six runs of one benchmark. A write of this crate is one `Storage<T>::write` call that the write benchmark makes on a `SharedDb`. A write is stored when a read of the database after the run returns its row.

**MUST statements:**

- The median write rate of this crate in the write benchmark MUST be at least 46,000 writes per second.
- The median write rate of this crate in the write benchmark MUST be at least the median write rate of the reference in the same benchmark.
- Every write that returned `Ok` in a run MUST be stored in the database when the run ends.
- The write benchmark MUST fail when a write of this crate returns an error.

### Rationale

The owner on 2026-12-04: "I expect 46k writes/second or better with zero errors and extensibility >= atm-core implementation." The crate is copied from atm-core for its measured write rate (PRD-STO-3), so the copy must not be slower than the original on the same host. The MUST lines are unchanged from version 0.1.0; two definitions were added.

### Success Criteria

**Acceptance Criteria:**

- [ ] The write benchmark exits 0 on the controlled host of ADR-RUN-0015 and its committed JSON records both medians, the git SHA and the host label.
- [ ] The write benchmark compares the stored row count with the count of writes that returned `Ok` in each run.
