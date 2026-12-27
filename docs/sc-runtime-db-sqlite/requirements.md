# sc-runtime-db-sqlite Requirements

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg): the minimal set that traces to the PRD. Decision: ADR-RUN-0023 in `docs/architecture.md`. The crate's code is a copy of atm-core's SQLite storage at commit `08db61f4`; where this file is silent, the copied code is the reference and stays as copied. Records REQ-DBSQ-0001 to REQ-DBSQ-0005 (release 0.4.0) are superseded by the records below, and the numbers REQ-DBSQ-0006 to REQ-DBSQ-0019, REQ-DBSQ-0024 to REQ-DBSQ-0026 and REQ-DBSQ-0029 are not used. A test path in this file is relative to `crates/sc-runtime-db-sqlite/`.

## REQ-DBSQ-0020: Workspace member and one SQLite client

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `sc-runtime-db-sqlite` MUST be a member of this repository's Cargo workspace.
- `sc-runtime-db-sqlite` MUST use exactly one SQLite client.

### Rationale

Plan item 1 copies the atm-core SQLite implementation into a workspace crate.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo metadata` lists `sc-runtime-db-sqlite` as a workspace member.
- [ ] The crate uses exactly one SQLite client.

## REQ-DBSQ-0021: Public surface

**Status:** Proposed
**Version:** 0.5.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-24
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- With the cargo feature `sync`, the set of crate-root exports of `sc-runtime-db-sqlite` MUST equal `SharedDb`, `SharedReadPoolConfig`, `SqliteObservability`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`, `ReaderLaneMetricsSnapshot`, `ReaderLanesMetricsSnapshot`, `SqliteTx`, `SqlReader` and `SqlWriter` re-exported from `sc-storage`, and the module `sync`.
- Without the cargo feature `sync`, the set of crate-root exports of `sc-runtime-db-sqlite` MUST equal `SharedDb`, `SharedReadPoolConfig`, `SqliteObservability`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`, `ReaderLaneMetricsSnapshot`, `ReaderLanesMetricsSnapshot`, `SqliteTx`, and `SqlReader` and `SqlWriter` re-exported from `sc-storage`.

### Rationale

The SQLite adapter exposes the copied handle, pool configuration and observer types, plus the transaction handle and raw-SQL traits of REQ-DBSQ-0101, without an additional public surface. The module `sync` holds the sync forms of those items (REQ-STO-0105).

Amended 2026-12-07 (owner ruling, phase-h design, ADR-RUN-0026): admits `SqliteTx`, `SqlReader`, `SqlWriter`, the `sync` module and the reader-lane metrics snapshots `ReaderLaneMetricsSnapshot` and `ReaderLanesMetricsSnapshot`.

Amended 2026-12-24 (architect ruling, pyr, plan gate run-phase-l.32): `SqlReader` and `SqlWriter` are defined in `sc-storage` (REQ-STO-0107, ADR-RUN-0026 as amended) and stay in both export lists as the re-export `pub use sc_storage::{SqlReader, SqlWriter}`, so existing consumers do not break.

### Success Criteria

**Acceptance Criteria:**

- [ ] Without the cargo feature `sync`, the crate-root exports are exactly the ten named items, and `SqlReader` and `SqlWriter` are the same traits as `sc_storage::SqlReader` and `sc_storage::SqlWriter`.
- [ ] With the cargo feature `sync`, the crate-root exports are exactly the ten named items and the module `sync`.

## REQ-DBSQ-0022: Storage traits on SQLite

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-07
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- With the cargo feature `async`, `SharedDb` MUST implement `sc_storage::Reader<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `async`, `SharedDb` MUST implement `sc_storage::Writer<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `async`, `SharedDb` MUST implement `sc_storage::Transactional`.
- With the cargo feature `async`, `SqliteTx` MUST implement `sc_storage::Tx`.
- With the cargo feature `sync`, `SharedDb` MUST implement `sc_storage::sync::Reader<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `sync`, `SharedDb` MUST implement `sc_storage::sync::Writer<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `sync`, `SharedDb` MUST implement `sc_storage::sync::Transactional`.
- With the cargo feature `sync`, `sc_runtime_db_sqlite::sync::SqliteTx` MUST implement `sc_storage::sync::Tx`.

**MUST NOT statements:**

- The `sc_storage::sync` trait implementations of `sc-runtime-db-sqlite` MUST NOT call into an async runtime.

### Rationale

PRD-STO-1 and PRD-STO-6: SQLite implements the storage traits; each mode has its own cargo feature. ADR-RUN-0026 replaces the earlier storage traits and their blocking counterparts with one `Reader`/`Writer`/`Tx`/`Transactional` contract in an async form and a sync form.

Amended 2026-12-07 (owner ruling, ADR-RUN-0026): the `sc-storage` traits `Reader`, `Writer`, `Tx` and `Transactional` with the `async` and `sync` features replace `Storage`, `StorageQuery`, `AtomicStorage` and their blocking forms.

### Success Criteria

**Acceptance Criteria:**

- [ ] Tests exercise the storage traits with `async` and `sync` separately.
- [ ] The sync implementations contain no async runtime calls.

## REQ-DBSQ-0023: SQLite core copied from atm-core

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The SQLite core MUST be copied from atm-core at `08db61f4`.
- Every difference between the SQLite core and atm-core at `08db61f4` MUST be listed in the crate.

### Rationale

Plan item 1 copies the existing SQLite implementation.

### Success Criteria

**Acceptance Criteria:**

- [ ] Compare the SQLite core with atm-core at `08db61f4` and the differences listed in the crate.

## REQ-DBSQ-0027: SharedDb opens a file database in WAL journal mode

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** pyr  

### Requirement Statement

**MUST statements:**

- `SharedDb::new` MUST set the SQLite journal mode of the database file to WAL.
- `SharedDb::new` MUST return an error when SQLite reports a journal mode other than WAL.

### Rationale

PRD-STO-3 and PRD-STO-4: the connection settings are atm-core's, as copied; WAL is the one setting the write rate depends on.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test opens a file database with `SharedDb::new` and reads `wal` back from `PRAGMA journal_mode`.

## REQ-DBSQ-0028: Public failures use StorageError

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `StorageError` is the generated enum of `sc-storage`, another crate, so failures cross into callers as `sc_error::Error` carrying a `StorageError` code (REQ-STO-0004).

**MUST statements:**

- Every fallible public function of `sc-runtime-db-sqlite` MUST return `Result<T, sc_error::Error>` for some type `T`.

**MUST NOT statements:**

- Callers of `sc-runtime-db-sqlite` MUST NOT branch on SQLite error text.

### Rationale

PRD-ENG-8: callers handle typed storage failures.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspect public function signatures for the error type.
- [ ] Inspect caller branches for comparisons against SQLite error text.

## REQ-DBSQ-0030: Snapshot read on a pooled reader

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-09
**Last Updated:** 2026-12-09
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- A snapshot read call MUST run its closure inside exactly one `BEGIN DEFERRED` read transaction on one pooled reader connection.
- A snapshot read call MUST complete while another connection holds a `BEGIN IMMEDIATE` transaction on the same database.

**MUST NOT statements:**

- A statement in a snapshot read call MUST NOT see a write that another connection committed after the first statement of that call.

### Rationale

Owner ruling 2026-12-09: beads-cache store-sqlite needs several reads that agree with each other (ADR-STORE-0004, single-snapshot multi-value reads) through its one `SharedDb` (ADR-BDC-0017). A deferred read transaction on a reader connection gives one snapshot without taking the writer lock. The call adds no crate-root export (REQ-DBSQ-0021 is unchanged).

### Success Criteria

**Acceptance Criteria:**

- [ ] A test commits a row from another connection between two queries in one snapshot read call; the second query does not see the row.
- [ ] A test holds `BEGIN IMMEDIATE` on another connection; a snapshot read call completes before that transaction ends.
- [ ] A test observes that the closure's queries run between one `BEGIN DEFERRED` and one `COMMIT` on one reader connection.

## REQ-DBSQ-0031: Snapshot read failures

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-09
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002): the adapter returns
`sc_error::Error` ([REQ-DBSQ-0028](requirements.md)).

**MUST statements:**

- A snapshot read call MUST return an `sc_error::Error` carrying the `StorageError` code `STO.INVALID` when its closure runs a statement that is not read-only.
- A snapshot read call MUST return the error that its closure returns.
- After a closure error, the reader connection of that snapshot read call MUST hold no open transaction.
- A snapshot read call MUST return an error when its closure ends the read transaction itself.

### Rationale

Owner ruling 2026-12-09: a snapshot read (REQ-DBSQ-0030) only reads, so a write is invalid input. A failed call rolls back its read transaction, so the pooled reader connection stays usable for the next read.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test runs an `INSERT` in a snapshot read call and gets error code `STO.INVALID`.
- [ ] A test returns an error from the closure and gets that error from the call.
- [ ] After a closure error, a test runs another snapshot read call on the reader pool and it succeeds.
- [ ] A test runs `COMMIT` inside the closure and the call returns an error.

## NFR-DBSQ-0001: SQLite write rate

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-09
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- The `sc-runtime-db-sqlite` write benchmark MUST report a benchmark median of at least 140,000 row writes per second.
- The SQLite report JSON under `site/reports/benchmark/data/` MUST show a transaction benchmark median for `sc-runtime-db-sqlite` of at least 24,000 row writes per second.
- The `sc-runtime-db-sqlite` write benchmark MUST measure 11 benchmark runs.
- The `sc-runtime-db-sqlite` transaction benchmark MUST measure 11 benchmark runs.
- The `sc-runtime-db-sqlite` write benchmark MUST report zero write errors.
- The `sc-runtime-db-sqlite` transaction benchmark MUST report zero errors.

### Rationale

Plan item 7 preserves the copied writer’s performance. The configured SQLite floors determine acceptance for each benchmark case.

### Success Criteria

**Acceptance Criteria:**

- [ ] The reported write benchmark median is at least 140,000 row writes per second.
- [ ] The reported transaction benchmark median is at least 24,000 row writes per second.
- [ ] The report records 11 runs for each SQLite benchmark case.
- [ ] The write benchmark reports zero write errors.
- [ ] The transaction benchmark reports zero errors.

## REQ-DBSQ-0101: Raw SQL is available on SQLite

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- On its `Tx` handle, `sc-runtime-db-sqlite` MUST implement `SqlReader::query` with SQL text and positional parameters as inputs.
- On its `Tx` handle, `sc-runtime-db-sqlite` MUST implement `SqlWriter::execute` with SQL text and positional parameters as inputs.
- A single transaction outcome MUST apply to both the raw SQL statements and the typed writes performed through the same `Tx`.

**MUST NOT statements:**

- `SqlReader::query` MUST NOT interpolate parameters into the SQL text.
- In `SqlWriter::execute`, parameter values MUST NOT be interpolated into the SQL statement text.

### Rationale

Queries the storage traits do not cover (JOIN, UNION, GROUP BY, triggers, FTS) go through a parameterized raw-SQL extension (phase-h PRD section 2, Raw SQL). Binding it to the transaction handle lets raw deletes and compound reads share a transaction with typed writes, as beads-cache does, without a second transaction framework.

### Success Criteria

**Acceptance Criteria:**

- [ ] A JOIN with a `?` parameter returns the expected rows.
- [ ] A parameter containing `'; DROP TABLE x; --` is stored as text.
- [ ] A closure that makes a typed insert and a raw `DELETE` and then returns `Err` leaves both undone.
