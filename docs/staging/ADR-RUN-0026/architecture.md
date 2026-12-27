# Decision: One Reader/Writer storage contract for rusqlite and sqlx

**Status:** Active  
**Version:** 0.5.0
**Created:** 2026-12-06  
**Last Updated:** 2026-12-27
**Owner:** arch-ai  
**Decision Date:** 2026-12-06  

---

## ADR-RUN-0026: One Reader/Writer storage contract for rusqlite and sqlx

**Status:** Active  

### Context

Activated 2026-12-07, owner ruling (Rand approved the phase-h intent).

The existing storage contract does not express two required write operations: delete within a transaction and returning the inserted row key. It currently has five async traits and five blocking twins, and the replacement must serve rusqlite and sqlx.

Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5): a generated project creates its SQLite schema through sqlx migrations (ANC-027, REQ-RUN-0339), so the generated `store-sqlite` uses sqlx beside the rusqlite adapter.

### Decision

One storage contract, with its code in `async/` and `sync/`; richer queries via raw SQL on the SQLite transaction handle and on the sqlx Postgres and MySQL transaction handles. One `SqlReader`/`SqlWriter` pair, in `async/` and `sync/`, is defined in `sc-storage` and implemented by both adapters; the SQLite adapter implements the `sc-storage` pair instead of defining its own. Amended 2026-12-24 (owner ruling, Rand 2026-12-24: "add to plan: Adding it to the sqlx adapter is small: query/execute on its transaction"); the consumer is application Rust code (REQ-DBSX-0004). This amends ADR-RUN-0023 and the sc-storage rows of ADR-RUN-0024.

The schema is not part of the storage contract. For SQLite, the schema is applied by sqlx migrations held in the `migrations/` directory of the generated `store-sqlite` crate, and those migrations run inside the one table management function of REQ-RUN-0333. The rusqlite adapter stays the SQLite writer behind this contract; sqlx carries only the migrations. Amended 2026-12-19. As option A of run-phase-j.5 states, this amends ADR-RUN-0012 point 1 and ADR-RUN-0301 point 3, which say the generated `store-sqlite` has no sqlx dependency.

Revision 3 of the phase-h PRD fixes the shape; the obligations are the records: readers [REQ-STO-0101](../../sc-storage/requirements.md), writers and the two key shapes [REQ-STO-0102](../../sc-storage/requirements.md), one filter with reads-only order and paging [REQ-STO-0103](../../sc-storage/requirements.md), the exclusive transaction [REQ-STO-0104](../../sc-storage/requirements.md) and its rerun after a write conflict [REQ-STO-0112](../../sc-storage/requirements.md), the sync and async folders [REQ-STO-0105](../../sc-storage/requirements.md), raw SQL on the SQLite transaction [REQ-DBSQ-0101](../../sc-runtime-db-sqlite/requirements.md), and raw SQL on the sqlx transaction [REQ-DBSX-0004](../../sc-runtime-db-sqlx/requirements.md).

### Rationale

The same traits serve rusqlite and sqlx (phase-h PRD section 2, Storage traits). Keeping the schema outside the contract lets SQLite share the sqlx migrations mechanism of Postgres and MySQL (REQ-RUN-0339) while its rows still go through the rusqlite adapter.

### Consequences

rusqlite and sqlx adapters can use the same storage contract, including one raw SQL pair, so application Rust code moves between engines without a second raw SQL API. atm-core and beads-cache must adapt their calls when they migrate. The costs: `Tx` repeats the `Writer` operations as its own trait, and because an adapter may rerun a transaction closure after a write conflict, the closure must have no effects outside the handle. The generated `store-sqlite` links `libsqlite3-sys` through both rusqlite and sqlx, so the two must agree on one `libsqlite3-sys` version; Rand accepted this risk on 2026-12-19, with one lockfile pin and CI failing when the two disagree.

### Alternatives Considered

#### Alternative 1: Keep the existing storage traits

**Description:**

Keep the five async traits and their five blocking counterparts.

**Why Rejected:**

The existing traits lack the two write operations named in the Context. The shared reader and writer contract is the choice recorded in the Phase H PRD.

#### Alternative 2: A shared transaction handle that implements `Writer<T>`

**Description:**

The closure receives `&Tx`, and `Tx` implements `Writer<T>` with `&self` receivers like a store.

**Why Rejected:**

A shared handle needs per-transaction locking or wrapper dispatch in every adapter. The exclusive handle owns the transaction's state directly; the cost is that `Tx` repeats the `Writer` operations as its own trait.

#### Alternative 3: A one-shot `AsyncFnOnce` closure

**Description:**

The closure runs once and the adapter never reruns it.

**Why Rejected:**

A write conflict could not be retried inside the adapter, so every caller would need its own retry loop.

### Related Documents

- Source: [the phase-h PRD](../../plans/phase-h/sc-cron-split-prd.md), revision 3, sections 2 and 4.
- REQ-RUN-0333 (one table management function), in `docs/requirements.md`; [REQ-RUN-0339](../REQ-RUN-0339/requirements.md); phase J anchor ANC-027 (#437); decision bead run-phase-j.5.
- [REQ-STO-0101 to REQ-STO-0113](../../sc-storage/requirements.md), [REQ-DBSQ-0101](../../sc-runtime-db-sqlite/requirements.md), [REQ-DBSX-0004](../../sc-runtime-db-sqlx/requirements.md).
