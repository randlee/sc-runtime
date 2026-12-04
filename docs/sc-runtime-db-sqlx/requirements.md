# sc-runtime-db-sqlx Requirements

**Status:** Active as of 2026-12-02, except REQ-DBSX-0003, which is Proposed until the items of ADR-RUN-0023 decision 14 are recorded. Decisions: [ADR-RUN-0023](../architecture.md) and [ADR-RUN-0024](../architecture.md).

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
- The code that the Postgres adapter and the MySQL adapter share MUST exist once in `sc-runtime-db-sqlx`.
- The Postgres adapter MUST build its SQL text in code that the MySQL adapter does not call.
- The MySQL adapter MUST build its SQL text in code that the Postgres adapter does not call.

**MUST NOT statements:**

- The cargo tree of `sc-runtime-db-sqlx` with any feature set MUST NOT list `sqlx-sqlite`.
- The cargo tree of `sc-runtime-db-sqlx` with any feature set MUST NOT list `libsqlite3-sys`.

### Rationale

Postgres and MySQL are where sqlx is used (PRD-STO-2). One crate with a feature per engine replaces two generated crates that repeat each other. An application that also uses SQLite links one SQLite client library.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0.
- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0.
- [ ] The cargo tree with `--all-features` contains neither `sqlx-sqlite` nor `libsqlite3-sys`.
- [ ] A unit test per engine builds the SQL text of a write of one row type and asserts that engine's placeholder and identifier-quote characters.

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

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSX-0002.toml` matches at least once.
- [ ] A unit test holds every pool connection and asserts the deadline error and its retry flag.
- [ ] A test reads the isolation level inside a read-write transaction on each engine.
- [ ] The campaign of NFR-DBSX-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSX-0003: Schema registration on Postgres and MySQL

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. The registration lock of a schema owner is a lock that every registration of that schema owner takes before it runs a statement. A schema statement is a create statement or a statement of an upgrade step. MySQL commits each schema statement when it runs, so a MySQL transaction cannot undo one. `StorageError` is the error type of `sc-storage`. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. The table lock is the one lock of a database that every schema driver takes before it creates the table `schema_versions`. The lock wait is the longest time that a registration waits for the table lock or for a registration lock.

**MUST statements:**

- `sc-runtime-db-sqlx` MUST implement the async `register_schema` for Postgres.
- `sc-runtime-db-sqlx` MUST implement the async `register_schema` for MySQL.
- On Postgres, the adapter MUST commit the create statements and the target version of a schema owner in one transaction.
- On Postgres, the adapter MUST commit the statements, the data step and the end version of one upgrade step in one transaction.
- On MySQL, the adapter MUST store the end version of an upgrade step only after the last statement of that upgrade step has run.
- On MySQL, an upgrade step whose statement fails MUST leave the stored version at the start version of that upgrade step.
- On MySQL, the adapter MUST store the target version of a new schema owner only after the last create statement has run.
- On MySQL, a registration after a failed upgrade step MUST run that upgrade step again from its first statement.
- On MySQL, a failed upgrade step MUST return a `StorageError` with the code `DBSX.SCHEMA_STEP_INCOMPLETE`.
- On Postgres, the registration lock MUST be a transaction-level advisory lock on the schema owner.
- On MySQL, the registration lock MUST be a named lock on the schema owner, taken with `GET_LOCK`.
- On MySQL, the adapter MUST take the registration lock on the connection that runs the upgrade step.
- On Postgres, the table lock MUST be a transaction-level advisory lock on one fixed key.
- On MySQL, the table lock MUST be a named lock with one fixed name, taken with `GET_LOCK`.
- A registration MUST take its registration lock before it takes the table lock.
- On MySQL, the adapter MUST take the table lock on the connection that creates the table `schema_versions`.
- On MySQL, the adapter MUST release a named lock with `RELEASE_LOCK` before its connection returns to the pool.
- The lock wait MUST default to 10 seconds.
- A registration that has not taken a lock within the lock wait MUST return a `StorageError` of the kind `Timeout`.
- On MySQL, a failed create statement MUST return a `StorageError` with the code `DBSX.SCHEMA_STEP_INCOMPLETE`.
- `retryable()` MUST be true on the `StorageError` with the code `DBSX.SCHEMA_STEP_INCOMPLETE`.
- The `StorageError` with the code `DBSX.SCHEMA_STEP_INCOMPLETE` MUST state in `recovery()` that statements of the failed step may have been applied.
- On MySQL, the column `owner` of the table `schema_versions` MUST have the type `VARCHAR(255)`.

**MUST NOT statements:**

- `sc-runtime-db-sqlx` MUST NOT call `sqlx::migrate!`.

### Rationale

One library replaces the per-engine `sqlx::migrate!` files of the generated stores, so a consumer writes its schema once per engine and versions it one way. MySQL cannot roll a schema statement back; the stored version then still names the start of the failed step, and the consumer's statements for MySQL must be safe to run again, which is why the error is retryable. The fixed key, the fixed name, the 10 seconds and `VARCHAR(255)` are Proposed values; MySQL needs a bounded type for a primary key. The data step is provisional until the items that ADR-RUN-0023 decision 14 lists as not yet recorded are recorded.

### Success Criteria

**Acceptance Criteria:**

- [ ] `rg 'migrate!' crates/sc-runtime-db-sqlx/src` prints nothing.
- [ ] A test on Postgres runs an upgrade step whose second statement fails, and reads the start version and no table from the first statement.
- [ ] A test on MySQL runs an upgrade step whose second statement fails, and asserts the code `DBSX.SCHEMA_STEP_INCOMPLETE` and the start version.
- [ ] The same test then registers a spec whose second statement is corrected and whose first statement is safe to run again, and reads the end version.
- [ ] A test on MySQL runs create statements whose second statement fails, asserts the code `DBSX.SCHEMA_STEP_INCOMPLETE` with `retryable()` true and no stored version, then registers a corrected spec and reads the target version.
- [ ] A test per engine holds the registration lock of a schema owner on a second connection, registers that owner with a shortened lock wait option, and asserts the kind `Timeout`.
- [ ] The tests of REQ-STO-0008, REQ-STO-0009 and REQ-STO-0010 pass on Postgres and on MySQL.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024
- ADR-RUN-0023

## REQ-DBSX-0004: The Postgres adapter type and its open options

**Status:** Proposed  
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

### Rationale

The owner decided that the sqlx adapters mirror the names of the SQLite adapter per engine: `SqliteDatabase`, `SqliteDatabase::open` and `SqliteOpenOptions` (REQ-DBSQ-0015) become `PostgresDatabase`, `PostgresDatabase::open` and `PostgresOpenOptions`. `SqliteOpenOptions` carries the SQLite limits; `PostgresOpenOptions` carries the pool deadline of REQ-DBSX-0002 the same way.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0 with a test that calls `PostgresDatabase::open` with a `PostgresOpenOptions`.
- [ ] A unit test builds a `PostgresOpenOptions` with a set pool deadline and reads that pool deadline back.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSX-0005: The MySQL adapter type and its open options

**Status:** Proposed  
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

### Rationale

The owner decided that the sqlx adapters mirror the names of the SQLite adapter per engine: `SqliteDatabase`, `SqliteDatabase::open` and `SqliteOpenOptions` (REQ-DBSQ-0015) become `MySqlDatabase`, `MySqlDatabase::open` and `MySqlOpenOptions`, with MySQL spelled `MySql` as `sqlx` spells it. `SqliteOpenOptions` carries the SQLite limits; `MySqlOpenOptions` carries the pool deadline of REQ-DBSX-0002 the same way.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0 with a test that calls `MySqlDatabase::open` with a `MySqlOpenOptions`.
- [ ] A unit test builds a `MySqlOpenOptions` with a set pool deadline and reads that pool deadline back.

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

- [ ] `just --justfile scripts/benchmark/justfile benchmark-gate storage` exits 0 on the controlled host.
- [ ] The committed campaign JSON records both p50 values per engine, the git SHA and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0015
