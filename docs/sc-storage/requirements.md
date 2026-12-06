# sc-storage Requirements

**Status:** Phase-h (2026-12-06): REQ-STO-0101..0106 define the Reader/Writer/Transactional contract (ADR-RUN-0026). REQ-STO-0002, 0004 and 0006 remain active; 0001, 0003, 0005 and 0012 are retired. Record numbers REQ-STO-0007 to REQ-STO-0011 are not used.

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Retired (2026-12-06, superseded by REQ-STO-0101, REQ-STO-0102 — phase-h PRD)
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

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

**Status:** Retired (2026-12-06, superseded by REQ-STO-0104 — phase-h PRD)
**Version:** 0.2.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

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

**Status:** Retired (2026-12-06, superseded by REQ-STO-0105 — phase-h PRD)
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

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

**Status:** Retired (2026-12-06, superseded by REQ-STO-0103 — phase-h PRD)
**Version:** 0.3.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-05
**Owner:** sc-runtime maintainers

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

- `sc-storage` MUST define `Reader<T>` with `get`, `select` and `count`, and no method that changes data.

### Rationale

`Reader` gives read-only access; editors use `Writer` (phase-h PRD section 2, Storage traits; ADR-RUN-0026).

### Success Criteria

**Acceptance Criteria:**

- [ ] A read-only adapter implementing only `Reader<T>` compiles and passes the shared reader conformance suite.

## REQ-STO-0102: Writers can read and change rows

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Writer<T>` MUST extend `Reader<T>` and add `insert` (returning the key), `upsert`, `delete` and `delete_where`.

### Rationale

Editors read and change rows through one trait, and an insert returns the row's key (ADR-RUN-0026).

### Success Criteria

**Acceptance Criteria:**

- [ ] The shared conformance suite inserts a row with an auto key and reads it back by the returned key.

## REQ-STO-0103: Queries cover filtering, ordering and paging

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Query` MUST support the operators eq, ne, lt, le, gt, ge, in, like, is_null and is_not_null combined with AND, plus order, limit and offset.

### Rationale

beads-cache's common query set must be expressible through the traits (phase-h PRD section 1).

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite checks each operator, a two-column order and limit/offset paging against SQLite and the sqlx adapter.

## REQ-STO-0104: Groups of reads and writes can run atomically

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- `Transactional::transaction` MUST commit every write in the closure when it returns `Ok` and none when it returns `Err`.
- The transaction handle MUST implement `Writer<T>` for every row type, including `delete`.
- An adapter MUST rerun the closure when the transaction ends in a write conflict.

### Rationale

`Transactional` runs atomic groups; today's transaction handle cannot delete (ADR-RUN-0026).

### Success Criteria

**Acceptance Criteria:**

- [ ] A closure that inserts two rows then returns `Err` leaves neither row.

## REQ-STO-0105: Sync and async are separate features with the same traits

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- The `async` feature MUST expose the traits with `async fn`, and the `sync` feature the same traits without `async`.
- Feature-specific code MUST live in `src/async/` and `src/sync/`.

### Rationale

Sync and async are feature flags, like reqwest's `blocking`, with flagged code in `sync/` and `async/` folders (phase-h PRD section 2, Sync/async).

### Success Criteria

**Acceptance Criteria:**

- [ ] The crate builds with `--no-default-features --features sync`.
- [ ] The crate builds with `--features async`.
- [ ] The crate builds with both features.

## REQ-STO-0106: Public storage items name their record

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-06
**Owner:** arch-ai

### Requirement Statement

**MUST statements:**

- Every public trait, struct and method in sc-storage MUST carry a `#[sc_lint(record("<ID>"))]` attribute naming the record that requires it.

### Rationale

Public storage items carry a `#[sc_lint(...)]` attribute naming their record (phase-h PRD section 2, Records in code). Depends on sc-lint adding the `record` directive (phase-h PRD section 8, item 1).

### Success Criteria

**Acceptance Criteria:**

- [ ] sc-lint reports zero public sc-storage items without a record attribute.
