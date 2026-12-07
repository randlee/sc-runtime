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
**Version:** 0.3.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- `sc-runtime-db-sqlite` MUST export only `SharedDb`, `SharedReadPoolConfig`, `SqliteObservability`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`, `ReaderLaneMetricsSnapshot` and `ReaderLanesMetricsSnapshot`.

### Rationale

The SQLite adapter exposes the copied handle, pool configuration, observer types and reader-lane metrics snapshots through its declared public facade.

### Success Criteria

**Acceptance Criteria:**

- [ ] The crate-root exports contain only the seven named types.

## REQ-DBSQ-0022: Storage traits on SQLite

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- With the cargo feature `async`, `SharedDb` MUST implement `Storage<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `async`, `SharedDb` MUST implement `StorageQuery<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `async`, `SharedDb` MUST implement `AtomicStorage`.
- With the cargo feature `blocking`, `SharedDb` MUST implement `BlockingStorage<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `blocking`, `SharedDb` MUST implement `BlockingStorageQuery<T>` for every type `T` that implements `StorageRow`.
- With the cargo feature `blocking`, `SharedDb` MUST implement `BlockingAtomicStorage`.

**MUST NOT statements:**

- The blocking implementations of `SharedDb` MUST NOT call into an async runtime.

### Rationale

PRD-STO-1 and PRD-STO-6: SQLite implements the storage traits; each mode has its own cargo feature.

### Success Criteria

**Acceptance Criteria:**

- [ ] Tests exercise the storage traits with `async` and `blocking` separately.
- [ ] The blocking implementations contain no async runtime calls.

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
**Version:** 0.3.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- Every fallible public function of `sc-runtime-db-sqlite` MUST return `Result<T, StorageError>` for some type `T`.

**MUST NOT statements:**

- Callers of `sc-runtime-db-sqlite` MUST NOT branch on SQLite error text.

### Rationale

PRD-ENG-8: callers handle typed storage failures.

### Success Criteria

**Acceptance Criteria:**

- [ ] Inspect public function signatures for the error type.
- [ ] Inspect caller branches for comparisons against SQLite error text.

## NFR-DBSQ-0001: SQLite write rate

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-04
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- In the write and transaction benchmarks, `sc-runtime-db-sqlite` MUST achieve median rates of at least 140,000 and 24,000 row writes per second respectively, each at least the atm-core median on the same host.
- The write benchmark of `sc-runtime-db-sqlite` MUST complete with zero write errors.
- On the same host, the write rate of `sc-runtime-db-sqlite` MUST be at least the write rate of `atm-core` in the write benchmark.

### Rationale

Plan item 7 preserves the copied writer’s performance.

### Success Criteria

**Acceptance Criteria:**

- [ ] The write and transaction benchmarks report median rates of at least 140,000 and 24,000 row writes per second respectively, zero errors and each median no lower than atm-core on the same host.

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
