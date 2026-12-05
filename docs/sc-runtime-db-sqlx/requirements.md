# sc-runtime-db-sqlx Requirements

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg): the minimal set that traces to the PRD. Decision: ADR-RUN-0023 in `docs/architecture.md`. Record numbers REQ-DBSX-0003 to REQ-DBSX-0005 and NFR-DBSX-0001 are not used.

## REQ-DBSX-0001: One sqlx adapter crate with an engine per cargo feature

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on PostgreSQL and MySQL with the `sqlx` library. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. `AtomicStorage` is the trait of `sc-storage` whose method `transaction` runs several row operations as one atomic unit. A row type is a Rust type that implements `StorageRow`. The cargo tree of `sc-runtime-db-sqlx` is the output of `cargo tree -p sc-runtime-db-sqlx -e normal --prefix none --all-features`.

**MUST statements:**

- `sc-runtime-db-sqlx` MUST export the type `PostgresDatabase` under the cargo feature `postgres`.
- `sc-runtime-db-sqlx` MUST export the type `MySqlDatabase` under the cargo feature `mysql`.
- `PostgresDatabase` MUST implement `Storage<T>` for every row type.
- `PostgresDatabase` MUST implement `AtomicStorage`.
- `MySqlDatabase` MUST implement `Storage<T>` for every row type.
- `MySqlDatabase` MUST implement `AtomicStorage`.
- The tests of the crate MUST run the conformance suite of REQ-STO-0006 against a PostgreSQL server and against a MySQL server.

**MUST NOT statements:**

- The cargo tree of `sc-runtime-db-sqlx` MUST NOT list `sqlx-sqlite`.
- The cargo tree of `sc-runtime-db-sqlx` MUST NOT list `libsqlite3-sys`.

### Rationale

PRD-STO-2: "SQLite, Postgres and MySQL are interchangeable behind the storage trait. Postgres and MySQL are where sqlx is used." One crate with a feature per engine lets an application link only the engine it uses. An application that also uses SQLite links one SQLite client library, the one of `sc-runtime-db-sqlite`. How the crate shares code between the two engines is design and is not recorded.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0.
- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0.
- [ ] The conformance suite passes against a real PostgreSQL server and against a real MySQL server.
- [ ] The cargo tree of `sc-runtime-db-sqlx` contains neither name.

## REQ-DBSX-0002: The sqlx adapter uses a connection pool and serializable transactions

**Status:** Proposed  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-05  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The pool is the `sqlx` connection pool of one database. An operation is a `Storage<T>` call or an `AtomicStorage::transaction` call on a `PostgresDatabase` or a `MySqlDatabase`. The pool deadline is the longest time an operation waits for a pool connection. A serialization failure is the engine's report that a transaction must be run again. A retry is a further producer run that the adapter starts inside one `AtomicStorage::transaction` call (REQ-STO-0003). The `open` function is `PostgresDatabase::open` or `MySqlDatabase::open`.

**MUST statements:**

- Every operation MUST run on a connection taken from the pool.
- The `open` function MUST let the caller set the pool deadline, the pool size and the number of retries.
- The pool deadline, the pool size and the number of retries MUST each have a finite default.
- An operation whose wait for a pool connection reaches the pool deadline MUST return a `StorageError` of the kind `Timeout` with `retryable()` true.
- An `AtomicStorage::transaction` call MUST run at the SQL isolation level `SERIALIZABLE`.
- A transaction that fails for a serialization failure after its last retry MUST return a `StorageError` of the kind `Conflict`.

### Rationale

PRD-STO-2, and for the transaction PRD-STO-6 and PRD-STO-8. PostgreSQL and MySQL run concurrent writers in the server, so a pool is the direct design. Serializable isolation keeps a read-then-write transaction correct under concurrent writers, which is what one atomic unit means on a server. The default values are the implementer's and are stated in the crate's documentation, not here.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test holds every pool connection and asserts the kind `Timeout` and `retryable()` true.
- [ ] A test reads the isolation level inside a transaction on each engine.
- [ ] A test on each engine forces a serialization failure on every run and asserts the kind `Conflict` after the configured number of retries.
