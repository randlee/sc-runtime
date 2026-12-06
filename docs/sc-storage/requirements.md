# sc-storage Requirements

**Status:** Phase-h (2026-12-06): REQ-STO-0101..0106 define the Reader/Writer/Transactional contract (ADR-RUN-0026). REQ-STO-0002, 0004 and 0006 remain active; 0001, 0003, 0005 and 0012 are retired. Record numbers REQ-STO-0007 to REQ-STO-0011 are not used.

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Superseded  
**Superseded By:** REQ-STO-0101  
<!-- also superseded by REQ-STO-0102 -->
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST statements:**

- The `Storage<T>` trait MUST expose the method set {`read`, `read_all`, `write`}.

### Rationale

PRD-STO-1 and plan item 2 require the base trait for reading and writing rows.

### Success Criteria

**Acceptance Criteria:**

- [ ] The `Storage<T>` declaration contains `read`, `read_all` and `write`.

## REQ-STO-0002: A row type describes its own table

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-04  
**Owner:** pyr  

### Requirement Statement

**MUST statements:**

- A row type MUST state its row description through `StorageRow`.
- A row type MUST encode itself to column values through `StorageRow`.
- A row type MUST decode itself from column values through `StorageRow`.

### Rationale

`Storage<T>` (PRD-STO-1) cannot read or write a row without its table, key and columns, and the same row type must serve every engine (PRD-STO-2).

### Success Criteria

**Acceptance Criteria:**

- [ ] `sc-storage` exports `StorageRow` with the table, columns, key columns, encode and decode items.

## REQ-STO-0003: Several row operations run as one atomic transaction

**Status:** Superseded  
**Superseded By:** REQ-STO-0104  
**Version:** 0.2.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST statements:**

- `AtomicStorage::transaction` MUST commit the row operations of one producer run in a single transaction.
- `AtomicStorage::transaction` MUST discard every row operation of a producer run that returns an error.
- An adapter MUST retry a producer run that ends in a conflict.

### Rationale

PRD-STO-6 and PRD-STO-8: one atomic unit with conflict retries (plan item 5).

### Success Criteria

**Acceptance Criteria:**

- [ ] A successful producer run commits all its row operations.
- [ ] A failed producer run leaves none of its row operations committed.
- [ ] A conflict causes another producer run.

## REQ-STO-0004: Storage failures are StorageError values

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- Every storage operation failure MUST be a `StorageError` classified by `StorageErrorKind`.
- `StorageError::retryable()` MUST report whether repeating the failed call is safe.

### Rationale

Plan item 3 uses typed storage failures at the adapter boundary.

### Success Criteria

**Acceptance Criteria:**

- [ ] An adapter failure is a `StorageError` with a `StorageErrorKind`.
- [ ] An error inspection test asserts the value returned by `StorageError::retryable()`.

## REQ-STO-0005: Separate async and blocking storage features

**Status:** Superseded  
**Superseded By:** REQ-STO-0105  
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST statements:**

- With the cargo feature `blocking`, `sc-storage` MUST export the blocking traits.

### Rationale

Plan item 8 provides separate blocking storage traits.

### Success Criteria

**Acceptance Criteria:**

- [ ] The blocking feature exports the blocking traits.

## REQ-STO-0006: Adapter conformance suite

**Status:** Proposed
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

### Requirement Statement

**MUST statements:**

- Each adapter crate MUST run the conformance suite from its tests.

### Rationale

PRD-STO-2 requires interchangeable storage adapters.

### Success Criteria

**Acceptance Criteria:**

- [ ] Each adapter crate calls the conformance suite in its tests.

## REQ-STO-0012: Filtered reads through StorageQuery<T>

**Status:** Superseded  
**Superseded By:** REQ-STO-0103  
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

Superseded on 2026-12-06 by the phase-h PRD.

### Requirement Statement

**MUST statements:**

- `StorageQuery<T>::read_where` MUST return only rows matching its filter.
- `StorageQuery<T>::read_where` MUST return rows sorted by its specified order.
- `StorageQuery<T>::read_where` MUST return no more rows than its limit.

### Rationale

Plan item 4a needs a filtered, ordered, limited read through the storage query trait.

### Success Criteria

**Acceptance Criteria:**

- [ ] Check the returned rows against the supplied filter, order and limit.

## REQ-STO-0101: Readers can only read

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `sc-storage` MUST define `Reader<T>`.
- `Reader<T>` MUST provide `get`.
- `Reader<T>` MUST provide `select`.
- `Reader<T>` MUST provide `count`.

**MUST NOT statements:**

- `Reader<T>` MUST NOT provide a method that changes data.

### Rationale

`Reader` gives read-only access; editors use `Writer` (phase-h PRD section 2, Storage traits; ADR-RUN-0026).

### Success Criteria

**Acceptance Criteria:**

- [ ] A read-only adapter implementing only `Reader<T>` compiles and passes the shared reader conformance suite.

## REQ-STO-0102: Writers can read and change rows

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Writer<T>` MUST extend `Reader<T>`.
- `Writer<T>` MUST provide `insert` returning the inserted row's key.
- If `T::GENERATED_KEY` is true, `insert` MUST return the one integer key assigned by the database.
- If `T::GENERATED_KEY` is false, `insert` MUST return the values of `KEY_COLUMNS` from the inserted row.
- `Writer<T>` MUST provide `upsert`.
- `Writer<T>` MUST provide `delete`.
- `Writer<T>` MUST provide `delete_where`.

### Rationale

Editors read and change rows through one trait, and an insert returns the row's key (ADR-RUN-0026). Two key shapes are supported: caller-owned keys (one or more columns) and one database-assigned integer column.

### Success Criteria

**Acceptance Criteria:**

- [ ] The shared conformance suite inserts a row with a generated key and reads it back by the returned key.
- [ ] The shared conformance suite inserts a row with a two-column caller-owned key and gets those two values back.

## REQ-STO-0103: Queries cover filtering, ordering and paging

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Filter` MUST provide equality filtering through the `eq` operator.
- `Filter` MUST support the `ne` filter operator.
- `Filter` MUST support the `lt` filter operator.
- `Filter` MUST support the `le` filter operator.
- `Filter` MUST support the `gt` filter operator.
- `Filter` MUST support the `ge` filter operator.
- `Filter` MUST support the `in` filter operator.
- `Filter` MUST support the `like` filter operator.
- `Filter` MUST support the `is_null` filter operator.
- `Filter` MUST support the `is_not_null` filter operator.
- `Filter` MUST combine its conditions with AND.
- `Query` MUST hold one `Filter`.
- `Query` MUST support ordering.
- `Query` MUST support a limit.
- `Query` MUST support an offset.
- `select` MUST take a `Query`.
- The `count` method MUST accept a `Filter` argument.
- The `delete_where` method MUST accept a `Filter` argument.

### Rationale

beads-cache's common query set must be expressible through the traits (phase-h PRD section 1). One predicate serves reads, counts and deletes; ordering and paging apply to reads only, so no engine needs ordered or limited deletes. Anything else is raw SQL (REQ-DBSQ-0101).

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite checks each operator, a two-column order and limit/offset paging against SQLite and the sqlx adapter.

## REQ-STO-0104: Groups of reads and writes can run atomically

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Transactional::transaction` MUST pass the closure a `&mut` reference to its transaction handle.
- The transaction handle passed to the closure MUST implement `Tx`.
- For every row type, `Tx` MUST provide `get`.
- For every row type, `Tx` MUST provide `select`.
- For every row type, `Tx` MUST provide `count`.
- For every row type, `Tx` MUST provide `insert`.
- `Tx` MUST let the closure insert or replace a row using `upsert`, for every row type.
- For every row type, `Tx` MUST provide `delete`.
- For every row type, `Tx` MUST provide `delete_where`.
- When a transaction closure returns `Ok`, `Transactional::transaction` MUST commit all writes made in that closure.
- If the closure returns `Err`, `Transactional::transaction` MUST commit none of the writes in the closure.
- After a write conflict, the adapter MUST roll back the transaction.
- When another attempt is allowed after it rolls back a write conflict, the storage adapter MUST rerun the closure.
- The storage adapter MUST document its transaction attempt limit.
- If a write conflict occurs on the last allowed transaction attempt, `Transactional::transaction` MUST return the conflict error.
- If a write conflict occurs on the last allowed transaction attempt, the returned conflict error MUST have `retryable()` true.

### Rationale

`Transactional` runs atomic groups; today's transaction handle cannot delete (ADR-RUN-0026). An exclusive handle needs no per-transaction synchronization. Because the closure may run more than once, it must have no effects outside the handle.

### Success Criteria

**Acceptance Criteria:**

- [ ] A closure that inserts two rows then returns `Err` leaves neither row.
- [ ] A closure that deletes a row through the handle and returns `Ok` removes it.
- [ ] A test adapter that reports one write conflict runs the closure twice and commits once.

## REQ-STO-0105: Sync and async are separate features with the same traits

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- The `async` feature MUST expose the storage traits with methods declared as `async fn`.
- The `sync` feature MUST expose the same storage traits as the `async` feature.
- In the `sync` feature, the storage trait methods MUST be declared without `async`.
- Source code specific to the `async` feature MUST live in `src/async/`.
- Source code specific to the `sync` feature MUST live in `src/sync/`.

### Rationale

Sync and async are feature flags, like reqwest's `blocking`, with flagged code in `sync/` and `async/` folders (phase-h PRD section 2, Sync/async). Storage is the only phase-h crate with a sync mode; invoke, Monty and cron are async only (ADR-RUN-0025).

### Success Criteria

**Acceptance Criteria:**

- [ ] The crate builds with `--no-default-features --features sync`.
- [ ] The crate builds with `--features async`.
- [ ] The crate builds with both features.

## REQ-STO-0106: Public storage items name their record

**Status:** Proposed
**Version:** 0.2.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Each public trait in sc-storage MUST carry a `#[sc_lint(record("<ID>"))]` attribute naming the record that requires the trait.
- Each public struct in sc-storage MUST carry a `#[sc_lint(record("<ID>"))]` attribute naming the record that requires the struct.
- Each public method in sc-storage MUST carry a `#[sc_lint(record("<ID>"))]` attribute naming the record that requires the method.
- When the same item has declarations in both `src/async/` and `src/sync/`, each declaration MUST carry `#[sc_lint(record("<ID>"))]`.

### Rationale

Public storage items carry a `#[sc_lint(...)]` attribute naming their record (phase-h PRD section 2, Records in code). Coverage is declarations only: a re-export is covered by the item it re-exports, and the crate has no macro-generated public items. Depends on sc-lint adding the `record` directive (phase-h PRD section 8, item 1).

### Success Criteria

**Acceptance Criteria:**

- [ ] sc-lint reports zero public sc-storage items without a record attribute.
