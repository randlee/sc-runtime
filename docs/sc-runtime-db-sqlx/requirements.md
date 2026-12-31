# sc-runtime-db-sqlx Requirements

**Status:** REQ-DBSX-0001 is Active (phase-h); REQ-DBSX-0002, REQ-DBSX-0004 (phase-l), REQ-DBSX-0006 and REQ-DBSX-0007 (split from REQ-DBSX-0002, phase-m), REQ-DBSX-0008 (phase-n health probes) and NFR-DBSX-0001 are Proposed; REQ-DBSX-0003 and REQ-DBSX-0005 are Deprecated. Decisions: [ADR-RUN-0023](../architecture.md) and [ADR-RUN-0026](../architecture.md). Amended 2026-12-07 to the phase-h storage design (owner ruling): the adapters implement the `sc-storage` traits `Reader<T>`, `Writer<T>` and `Transactional`.

<!-- Statuses are tracked per record below. -->

## REQ-DBSX-0001: One sqlx adapter crate with an engine per cargo feature

**Status:** Active
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-07  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The cargo tree of a crate is the output of `cargo tree -p <crate> -e normal --prefix none` with the named features. `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. An adapter is a type that implements the `sc-storage` traits `Reader<T>`, `Writer<T>` and `Transactional` for one database engine. The Postgres adapter is `PostgresStore`, the adapter of `sc-runtime-db-sqlx` for Postgres. The MySQL adapter is `MySqlStore`, the adapter of `sc-runtime-db-sqlx` for MySQL.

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

Postgres and MySQL are where sqlx is used (PRD-STO-2). One crate with a feature per engine replaces two generated crates that repeat each other. An application that also uses SQLite links one SQLite client library. Each engine feature also enables TLS through the sqlx TLS features; the connection URL selects it (for example `sslmode` on Postgres). Amended 2026-12-07: the adapter definition follows the phase-h contract of ADR-RUN-0026. ADR-RUN-0301 (one store crate per backend, legacy record format) is listed here rather than under Related Documents because it does not import.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features postgres` exits 0.
- [ ] `cargo check -p sc-runtime-db-sqlx --no-default-features --features mysql` exits 0.
- [ ] The cargo tree with `--all-features` contains neither `sqlx-sqlite` nor `libsqlite3-sys`.
- [ ] A unit test per engine builds the SQL text of a write of one row type and asserts that engine's placeholder and identifier-quote characters.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0026

## REQ-DBSX-0002: The sqlx adapter uses a connection pool

**Status:** Proposed  
**Version:** 1.0.0
**Created:** 2026-12-02  
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The pool is the `sqlx` connection pool that the application creates and passes to `PostgresStore::new` or `MySqlStore::new`. An operation is a `Reader<T>` call, a `Writer<T>` call or a `Transactional::transaction` call. A transaction is a `Transactional::transaction` call. A serialization failure is the engine's report that a transaction must be run again. The serializable isolation level is the SQL isolation level `SERIALIZABLE`. `StorageError` is the enum `sc-storage` declares with `sc_error::error_codes!` (amended 2026-12-27, ANC-002, ruling pyr R1: a failure is returned as `sc_error::Error` carrying a `StorageError` code, and the sc-error class replaces the kind). `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An attempt is one run of the closure of a transaction. The pool deadline is the longest time an operation waits for a pool connection.

Withdrawn (Amended 2026-12-07): "The pool deadline MUST have a finite default." Phase-h adapters use the pool the application owns, so the application sets the pool deadline. Read-write transactions: phase-h `Transactional` has no transaction mode, so every transaction runs at the serializable isolation level.

Split 2026-12-27 (ruling pyr, phase-m): serialization-conflict attempts moved to REQ-DBSX-0006 and the pool deadline to REQ-DBSX-0007.

**MUST statements:**

- Every operation of `sc-runtime-db-sqlx` MUST run on a connection taken from the pool.
- A transaction of `sc-runtime-db-sqlx` MUST run at the serializable isolation level.

### Rationale

Postgres and MySQL run concurrent writers in the server, so a pool is the direct design, and sharing the application's pool avoids a second pool. Serializable isolation keeps a check-then-insert transaction correct under concurrent writers. A writer channel is added only if a campaign measures it faster.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `.raptor/implements/REQ-DBSX-0002.toml` matches at least once.
- [ ] A test reads the isolation level inside a transaction on each engine.
- [ ] The campaign of NFR-DBSX-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0026

## REQ-DBSX-0006: The sqlx adapter retries a serialization conflict at most five attempts

**Status:** Proposed
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Split 2026-12-27 from REQ-DBSX-0002 (ruling pyr, phase-m). Definitions: The pool is the `sqlx` connection pool that the application creates and passes to `PostgresStore::new` or `MySqlStore::new`. An operation is a `Reader<T>` call, a `Writer<T>` call or a `Transactional::transaction` call. A transaction is a `Transactional::transaction` call. A serialization failure is the engine's report that a transaction must be run again. The serializable isolation level is the SQL isolation level `SERIALIZABLE`. `StorageError` is the enum `sc-storage` declares with `sc_error::error_codes!` (amended 2026-12-27, ANC-002, ruling pyr R1: a failure is returned as `sc_error::Error` carrying a `StorageError` code, and the sc-error class replaces the kind). `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An attempt is one run of the closure of a transaction. The pool deadline is the longest time an operation waits for a pool connection.

**MUST statements:**

- A transaction that fails for a serialization failure after its last attempt MUST return a `StorageError` of the class `CONFLICT`.
- `sc-runtime-db-sqlx` MUST start another attempt of a transaction only after a `StorageError` of the class `CONFLICT`.
- A transaction of `sc-runtime-db-sqlx` MUST make at most five attempts.

### Rationale

A serializable transaction can fail only because another writer ran at the same time, so running it again usually succeeds. The five-attempt limit is the one `sc-storage` shares with the SQLite adapter (`StorageError::retry`).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test makes every attempt of a transaction fail with a serialization failure and asserts five attempts and the class `CONFLICT`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0026

## REQ-DBSX-0007: A sqlx operation that reaches the pool deadline returns a retryable error

**Status:** Proposed
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Split 2026-12-27 from REQ-DBSX-0002 (ruling pyr, phase-m). Definitions: The pool is the `sqlx` connection pool that the application creates and passes to `PostgresStore::new` or `MySqlStore::new`. An operation is a `Reader<T>` call, a `Writer<T>` call or a `Transactional::transaction` call. A transaction is a `Transactional::transaction` call. A serialization failure is the engine's report that a transaction must be run again. The serializable isolation level is the SQL isolation level `SERIALIZABLE`. `StorageError` is the enum `sc-storage` declares with `sc_error::error_codes!` (amended 2026-12-27, ANC-002, ruling pyr R1: a failure is returned as `sc_error::Error` carrying a `StorageError` code, and the sc-error class replaces the kind). `sc-runtime-db-sqlx` is the workspace crate that implements the storage traits on Postgres and MySQL with the `sqlx` library. An attempt is one run of the closure of a transaction. The pool deadline is the longest time an operation waits for a pool connection.

**MUST statements:**

- An operation whose wait for a pool connection reaches the pool deadline MUST return a `StorageError`.
- `retryable()` MUST be true on the `StorageError` of an operation that reached the pool deadline.

### Rationale

The application owns the pool and sets the pool deadline; a wait that reaches it is a transient overload, so the caller may run the operation again.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test maps a pool timeout to a `StorageError` and asserts its retry flag.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0026

## REQ-DBSX-0003: Schema registration on Postgres and MySQL (withdrawn)

**Status:** Deprecated  
**Version:** 0.2.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-07  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Withdrawn (Amended 2026-12-07): phase-h dropped schema registration from the storage contract. ADR-RUN-0023 decision 5 leaves table creation and upgrade to the application's one management point, and `sc-storage` (ADR-RUN-0026) has no `register_schema`, `SchemaSpec`, `UpgradeStep` or advisory or named locks. `sc-runtime-db-sqlx` implements none of the statements below; they are kept as history and bind nothing.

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

## NFR-DBSX-0001: The sqlx adapter is no slower than the generated stores it replaces

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The admission workload is the worker count and the admission count of atm-core's `scripts/smoke/run_admission_capacity.py`. The controlled host is the benchmark host of ADR-RUN-0015. The old store is the generated `store-postgres` or `store-mysql` crate at the commit before `sc-runtime-db-sqlx` replaces it. A campaign is one run of the admission workload against the old store and against `sc-runtime-db-sqlx` for one engine on the controlled host. A p50 value is the median of the per-run values that the harness reports.

**MUST statements:**

- In a Postgres campaign, the p50 writes per second of `sc-runtime-db-sqlx` MUST be at least the p50 writes per second of the old store.
- In a MySQL campaign, the p50 writes per second of `sc-runtime-db-sqlx` MUST be at least the p50 writes per second of the old store.

### Rationale

atm-core has no Postgres or MySQL measurement to match. The existing generated store is the only measured reference, and the move must not lose performance.

### Success Criteria

**Acceptance Criteria:**

- [ ] For each committed Postgres and MySQL campaign JSON from the controlled host, compare the recorded p50 writes per second of `sc-runtime-db-sqlx` with the old store and confirm it is no lower.
- [ ] The committed campaign JSON records both p50 values per engine, the git SHA and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0015

## REQ-DBSX-0004: Raw SQL runs on the sqlx transaction handle

**Status:** Proposed
**Version:** 0.2.1
**Created:** 2026-12-23
**Last Updated:** 2026-12-27
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- The transaction handle of each sqlx adapter MUST return the result rows of a raw SQL read run with positional parameters.
- The transaction handle of each sqlx adapter MUST return the affected row count of a raw SQL write run with positional parameters.
- One transaction outcome MUST apply to both the raw SQL statements and the typed writes made through the same transaction handle.

**MUST NOT statements:**

- The transaction handle of each sqlx adapter MUST NOT interpolate parameter values into the raw SQL text.

### Rationale

Owner ruling R16 (pyr, 2026-12-23). The consumer is application Rust code; scripts use their own driver connection (ADR-RUN-0034 point 7). ANC-011, Rand: "we need to be able to insert custom queries into the same pipeline.  important detail for rapid prototyping". REQ-DBSQ-0101 gives SQLite this on its `Tx`; this record gives Postgres and MySQL the same, through the sqlx executor on the open transaction, by implementing the `SqlReader`/`SqlWriter` pair of `sc-storage` (ADR-RUN-0026 as amended 2026-12-24), so raw SQL steps and typed `sc-storage` steps share one transaction. The adapter may rerun the transaction closure after a write conflict (REQ-STO-0112, ADR-RUN-0026), so a closure that mixes raw and typed steps keeps no effects outside the handle. Amended 2026-12-24 (architect ruling, pyr, plan gate run-phase-l.32): the script justification (REQ-SCR-0002) is dropped. Amended 2026-12-27 (phase-m pass 3): the rerun is cited as REQ-STO-0112, split from REQ-STO-0104.

### Success Criteria

**Acceptance Criteria:**

- [ ] On Postgres, a transaction that makes a typed insert and a raw SQL update of the inserted row and returns `Ok` commits both.
- [ ] On MySQL, a transaction that makes a typed insert and a raw SQL update of the inserted row and returns `Ok` commits both.
- [ ] On each engine, a transaction that makes a typed insert and a raw SQL update and then returns `Err` leaves neither change.
- [ ] On each engine, a parameter containing `'; DROP TABLE x; --` is stored as text.
- [ ] On Postgres, a raw SQL `SELECT` with a `$1` parameter, run on the transaction handle, returns the expected rows.
- [ ] On MySQL, a raw SQL `SELECT` with a `?` parameter, run on the transaction handle, returns the expected rows.
- [ ] On Postgres, a raw SQL `UPDATE` of N rows, run on the transaction handle, returns an affected row count of N.
- [ ] On MySQL, a raw SQL `UPDATE` of N rows, run on the transaction handle, returns an affected row count of N.

### Related Documents

**Requirements:**

- REQ-DBSQ-0101
- REQ-STO-0112

**Architecture Decisions:**

- ADR-RUN-0026

## REQ-DBSX-0005: The sqlx adapters open read-only transactions that the database enforces

**Status:** Deprecated
**Version:** 0.3.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- On Postgres, the sqlx adapter MUST start each read-only transaction with `SET TRANSACTION READ ONLY`.
- On MySQL, the sqlx adapter MUST start each read-only transaction with `START TRANSACTION READ ONLY`.
- The transaction handle of a read-only transaction MUST return the result rows of a raw SQL read.
- The sqlx adapter MUST refuse a raw SQL statement from a script that is a guarded statement before it reaches the server.

### Rationale

Deprecated 2026-12-24 by the owner's recut 2 (Rand: "you only need to define the calling api for monty. this is overspecified."): the sqlx read-only transaction mode and the SQL statement guard are dropped; read-only is enforced by a read-only connection instead (REQ-SCR-0011). The statements below are kept for history and are not phase-l obligations.

Amended 2026-12-24 (owner, embedded Python): owner ruling 6 (Rand, 2026-12-24): raw SQL runs on all three engines in phase l, and the sqlx adapter gains a read-only transaction mode for readers. Ruling 2: read-only is enforced by the database, not by parsing SQL, so a Python reader handle (REQ-SCR-0011) runs in a read-only transaction and Postgres or MySQL itself refuses any write made in it. SQLite gets the same through its read-only raw read (REQ-DBSQ-0101). The raw SQL methods are REQ-DBSX-0004; this record adds only the read-only mode. Split from REQ-DBSX-0004 on 2026-12-24. Amended 2026-12-24 (architect, pyr, plan critical review run-phase-l-ph-s4-c3): raw SQL from scripts refuses transaction-control and session statements, and on MySQL implicit-commit statements, before they reach the server, mirroring the SQLite `raw_guard` authorizer (REQ-DBSQ-0101), so a script can bypass neither the read-only mode nor transaction atomicity (ADR-RUN-0034 point 17).

### Success Criteria

**Acceptance Criteria:**

- [ ] On Postgres, a raw SQL `UPDATE` run in a read-only transaction fails with Postgres's read-only transaction error and changes no row.
- [ ] On MySQL, a raw SQL `UPDATE` run in a read-only transaction fails with MySQL's read-only transaction error and changes no row.
- [ ] On each engine, a raw SQL `SELECT` run in a read-only transaction returns the expected rows.
- [ ] On Postgres, a script's `COMMIT`, `SET TRANSACTION READ WRITE` and `SET search_path` are refused without being sent; on MySQL, the same and a `CREATE TABLE` (implicit commit) are refused without being sent.

### Related Documents

**Requirements:**

- REQ-DBSX-0004
- REQ-DBSQ-0101
- REQ-SCR-0011
