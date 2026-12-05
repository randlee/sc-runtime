# sc-storage Requirements

**Status:** Proposed on 2026-12-05 for the phase-g reset (bead run-m9jg): the minimal set that traces to the PRD. Decision: ADR-RUN-0023 in `docs/architecture.md`. Record numbers REQ-STO-0007 to REQ-STO-0011 are not used.

## REQ-STO-0001: Storage<T> reads and writes rows

**Status:** Proposed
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

**Status:** Proposed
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

**Status:** Proposed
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

**Status:** Proposed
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
