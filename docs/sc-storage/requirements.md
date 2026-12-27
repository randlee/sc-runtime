# sc-storage Requirements

**Status:** Phase-h (2026-12-06): REQ-STO-0101..0106 define the Reader/Writer/Transactional contract (ADR-RUN-0026). REQ-STO-0107 (2026-12-24) defines the raw SQL pair `SqlReader` and `SqlWriter`. Phase-m (2026-12-27, D21): REQ-STO-0108 is split from REQ-STO-0106; (D32) REQ-STO-0109 to REQ-STO-0113 are split from REQ-STO-0104. REQ-STO-0002, 0004 and 0006 remain active; 0001, 0003, 0005 and 0012 are retired. Record numbers REQ-STO-0007 to REQ-STO-0011 are not used.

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

## REQ-STO-0004: Storage failures are StorageError values

**Status:** Proposed
**Version:** 0.4.0
**Created:** 2026-12-02
**Last Updated:** 2026-12-27
**Owner:** sc-runtime maintainers

### Requirement Statement

Amended 2026-12-27 (owner, phase-m, ANC-002; ruling pyr R1): `StorageError` is the enum `sc-storage` declares with `sc_error::error_codes!`; its sc-error class replaces `StorageErrorKind`. An adapter crate returns a storage failure as `sc_error::Error` carrying a `StorageError` code.

**MUST statements:**

- Every storage operation failure MUST carry a code of the `StorageError` enum that the `sc_error::error_codes!` invocation of `sc-storage` declares.
- `StorageError::retryable()` MUST report whether repeating the failed call is safe.

### Rationale

Plan item 3 uses typed storage failures at the adapter boundary.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test asserts that `StorageError::of` returns a variant, with its sc-error class, for an adapter failure.
- [ ] An error inspection test asserts the value returned by `StorageError::retryable()`.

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

## REQ-STO-0101: Readers can only read

**Status:** Active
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

**Status:** Active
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

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-07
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
- In every adapter, the `like` filter operator MUST treat each ASCII uppercase letter as equal to its lowercase letter.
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

Amended 2026-12-07 (owner ruling): `like` is ASCII case-insensitive (A-Z equals a-z) in every adapter, for example SQLite's native LIKE, PostgreSQL ILIKE, or MySQL with an explicit case-insensitive collation on the comparison. Non-ASCII case folding is not part of the contract. Keys, equality and ordering stay binary.

The MySQL adapter uses the `utf8mb4_0900_as_ci` collation (`crates/sc-runtime-db-sqlx/src/mysql.rs:36`), which requires MySQL 8.0 or later.

### Success Criteria

**Acceptance Criteria:**

- [ ] The conformance suite checks each operator, a two-column order and limit/offset paging against SQLite and the sqlx adapter.
- [ ] In the conformance suite, `like` with pattern `ab%` matches a stored `ABc`.

## REQ-STO-0104: A transaction closure receives an exclusive `Tx` handle

**Status:** Active
**Version:** 0.4.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32): the read operations of `Tx`
moved to [REQ-STO-0109](requirements.md), its write operations to
[REQ-STO-0110](requirements.md), commit and rollback to
[REQ-STO-0111](requirements.md), the conflict retry to
[REQ-STO-0112](requirements.md), and the final conflict error to
[REQ-STO-0113](requirements.md).

**MUST statements:**

- `Transactional::transaction` MUST pass the closure a `&mut` reference to its transaction handle.
- The transaction handle passed to the closure MUST implement `Tx`.

### Rationale

`Transactional` runs atomic groups (ADR-RUN-0026). An exclusive handle needs no per-transaction synchronization.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile test passes a closure taking `&mut impl Tx` to `Transactional::transaction`.

## REQ-STO-0109: `Tx` reads every row type

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-STO-0104](requirements.md).

**MUST statements:**

- For every row type, `Tx` MUST provide `get`.
- For every row type, `Tx` MUST provide `select`.
- For every row type, `Tx` MUST provide `count`.

### Rationale

A transaction reads through the same handle it writes through, so its reads see its own writes.

### Success Criteria

**Acceptance Criteria:**

- [ ] A compile test calls `get`, `select` and `count` on a `Tx` handle for a test row type.

## REQ-STO-0110: `Tx` writes every row type

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-STO-0104](requirements.md). Today's transaction handle cannot delete (ADR-RUN-0026).

**MUST statements:**

- For every row type, `Tx` MUST provide `insert`.
- `Tx` MUST let the closure insert or replace a row using `upsert`, for every row type.
- For every row type, `Tx` MUST provide `delete`.
- For every row type, `Tx` MUST provide `delete_where`.

### Rationale

Every write a `Writer` offers is available inside a transaction, including deletes.

### Success Criteria

**Acceptance Criteria:**

- [ ] A closure that deletes a row through the handle and returns `Ok` removes it.
- [ ] A compile test calls `insert`, `upsert`, `delete` and `delete_where` on a `Tx` handle for a test row type.

## REQ-STO-0111: A transaction commits on `Ok` and commits nothing on `Err`

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-STO-0104](requirements.md).

**MUST statements:**

- When a transaction closure returns `Ok`, `Transactional::transaction` MUST commit all writes made in that closure.
- If the closure returns `Err`, `Transactional::transaction` MUST commit none of the writes in the closure.

### Rationale

All or nothing is what makes a group of writes atomic.

### Success Criteria

**Acceptance Criteria:**

- [ ] A closure that inserts two rows then returns `Err` leaves neither row.
- [ ] A closure that inserts two rows then returns `Ok` leaves both rows.

## REQ-STO-0112: A storage adapter reruns a transaction after a write conflict

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-STO-0104](requirements.md).

**MUST statements:**

- After a write conflict, the adapter MUST roll back the transaction.
- When another attempt is allowed after it rolls back a write conflict, the storage adapter MUST rerun the closure.
- The storage adapter MUST document its transaction attempt limit.

### Rationale

Because the closure may run more than once, it must have no effects outside the handle.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test adapter that reports one write conflict runs the closure twice and commits once.
- [ ] Inspection: the adapter's rustdoc for `transaction` states its attempt limit.

## REQ-STO-0113: The last conflicting attempt returns a retryable `WriteConflict` error

**Status:** Active
**Version:** 1.1.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 (owner, phase-m, decision D32) from [REQ-STO-0104](requirements.md). Amended in pass 2 (ANC-002, D8, D9): the adapter returns `sc_error::Error`; `retryable()` stays a method of the generated `StorageError` enum. Amended 2026-12-27 (phase-m, D44): the variant is `StorageError::WriteConflict` (code `STO.CONFLICT`, class `CONFLICT`), because `error_codes!` rejects a row and a class with the same name.

**MUST statements:**

- If a write conflict occurs on the last allowed transaction attempt, `Transactional::transaction` MUST return an `sc_error::Error` whose `StorageError::of` value is `WriteConflict`.
- If a write conflict occurs on the last allowed transaction attempt, the `StorageError` value of the returned error MUST have `retryable()` true.

### Rationale

A caller can tell a conflict from other failures and may retry the whole operation later.

### Success Criteria

**Acceptance Criteria:**

- [ ] A test adapter that reports a write conflict on every attempt makes `transaction` return an error whose `StorageError::of` is `Some(StorageError::WriteConflict)` and whose `retryable()` is true.

## REQ-STO-0105: Sync and async are separate features with the same traits

**Status:** Active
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

**Status:** Active
**Version:** 0.3.0
**Created:** 2026-12-06
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Amended 2026-12-27 (phase-m, architect decision D21): the free-function and dual-declaration statements move to [REQ-STO-0108](requirements.md), which also holds the `error_codes!` exemption; at most four statements per record.

**MUST statements:**

- Each public trait in sc-storage MUST carry a record attribute.
- Each public struct in sc-storage MUST carry a record attribute.
- Each public enum in sc-storage, apart from the enum generated by `sc_error::error_codes!`, MUST carry a record attribute.
- Each public type alias in sc-storage MUST carry a record attribute.

### Rationale

Public storage items carry a `#[sc_lint(...)]` attribute naming their record (phase-h PRD section 2, Records in code). A record attribute is a `#[sc_lint(record("<ID>"))]` attribute whose `<ID>` names the record that requires the item it marks. Coverage is item declarations only (traits, structs, enums, type aliases and free functions); methods and impl items are covered by their type or trait (arch-ai 2026-12-06). A re-export is covered by the item it re-exports. The only macro-generated public item is the `StorageError` enum generated by `sc_error::error_codes!`, which is exempt (D21); its attribute is placed by REQ-STO-0108. Depends on sc-lint adding the `record` directive (phase-h PRD section 8, item 1).

### Success Criteria

**Acceptance Criteria:**

- [ ] sc-lint reports zero public sc-storage traits, structs, enums or type aliases without a record attribute, apart from the enum generated by `sc_error::error_codes!`.

## REQ-STO-0107: sc-storage defines the raw SQL pair `SqlReader` and `SqlWriter`

**Status:** Proposed
**Version:** 0.1.0
**Created:** 2026-12-24
**Last Updated:** 2026-12-24
**Owner:** pyr

### Requirement Statement

**MUST statements:**

- sc-storage MUST define the trait `SqlReader`, whose `query` method runs raw SQL with positional parameters on a transaction handle and returns the result rows.
- sc-storage MUST define the trait `SqlWriter`, whose `execute` method runs raw SQL with positional parameters on a transaction handle and returns the affected row count.

### Rationale

Owner ruling (Rand, 2026-12-24): "add to plan: Adding it to the sqlx adapter is small: query/execute on its transaction". ADR-RUN-0026, as amended 2026-12-24, puts one raw SQL pair in sc-storage so that application Rust code uses the same pair on every engine. The pair is a storage trait, so REQ-STO-0105 gives it its async form under `async` and its sync form under `sync`. A storage adapter may implement the pair: the SQLite adapter does (REQ-DBSQ-0101, re-exported by REQ-DBSQ-0021) and the sqlx adapters do (REQ-DBSX-0004). Created 2026-12-24 (architect ruling, pyr, plan gate run-phase-l.32).

### Success Criteria

**Acceptance Criteria:**

- [ ] sc-storage built with `--features async` exports `SqlReader` with an async `query` method and `SqlWriter` with an async `execute` method.
- [ ] sc-storage built with `--no-default-features --features sync` exports `SqlReader` with a `query` method and `SqlWriter` with an `execute` method, both declared without `async`.

## REQ-STO-0108: Storage free functions, split declarations and the generated error enum name their record

**Status:** Active
**Version:** 1.0.0
**Created:** 2026-12-27
**Last Updated:** 2026-12-27
**Owner:** arch-ai

### Requirement Statement

Split 2026-12-27 from [REQ-STO-0106](requirements.md) (phase-m, architect decision D21). A record attribute is a `#[sc_lint(record("<ID>"))]` attribute whose `<ID>` names the record that requires the item it marks.

**MUST statements:**

- Each public free function in sc-storage MUST carry a record attribute.
- When the same item has declarations in both `src/async/` and `src/sync/`, each declaration MUST carry a record attribute.
- When sc-lint reads record attributes on macro calls, the `sc_error::error_codes!` call in sc-storage MUST carry a record attribute.

### Rationale

Public storage items carry a `#[sc_lint(...)]` attribute naming their record (phase-h PRD section 2, Records in code). The generated enum has no source declaration to mark, so the attribute goes on the macro call when sc-lint can see it there (D21).

### Success Criteria

**Acceptance Criteria:**

- [ ] sc-lint reports zero public sc-storage free functions without a record attribute.
- [ ] Every declaration that appears in both `src/async/` and `src/sync/` carries a record attribute.
- [ ] When sc-lint reads attributes on macro calls, the `sc_error::error_codes!` call in sc-storage carries a record attribute.

### Related Documents

**Requirements:**

- REQ-STO-0106
