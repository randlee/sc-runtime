# Decision: Rusqlite writer is its own crate; template store-sqlite uses it

**Status:** Active  
**Version:** 1.3.0  
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27  
**Owner:** Rand Lee  
**Decision Date:** 2026-10-25  

---

## ADR-RUN-0012: Rusqlite writer is its own crate; template store-sqlite uses it

**Status:** Active  

### Context

Source: Owner, 2026-10-25. Copy the atm-core writer machine into a library crate. Do not put it behind a SQL trait shared with sqlx. Amends the "rejected for v0.1" alternative in [ADR-RUN-0301](../../architecture.md) for this crate only, and the absent-write-actor sentence in [ADR-RUN-0008](../../architecture.md). Points 1–7 of ADR-RUN-0301 stay in force for generated stores. Amended 2026-12-07: title, Context, points 1 and 2, and Consequences follow the phase-h storage design ([ADR-RUN-0023](../../architecture.md), [ADR-RUN-0026](../../architecture.md)).

Before phase-h, [ADR-RUN-0301](../../architecture.md) bound `template/crates/store-sqlite` to sqlx 0.9, typed `query!` functions, a read pool plus one write connection, and no write actor. Phase-h puts every store behind one `sc-storage` contract with this crate as its SQLite adapter ([ADR-RUN-0023](../../architecture.md) points 1 and 2). Amended 2026-12-07. A `StorageBackend` whose `execute` and `query` run the same SQL on rusqlite and on Postgres is the portable query layer that ADR rejects.

The measured atm-core path is a different mechanism: one rusqlite connection on one thread, a bounded channel, a 1 ms `yield_now` drain, `BEGIN IMMEDIATE`, one savepoint for a contiguous run of batchable executes, and a reply only after commit. Callers that need a second database construct a second writer. `sc-runtime` does not open either one.

**Problem Statement:** projects need the measured atm-core SQLite writer as a library crate, without a SQL layer that runs the same SQL on rusqlite and on sqlx. Amended 2026-12-07.

### Decision

1. `sc-runtime-db-sqlite` is a workspace crate. Its public handle is `SqliteWriter`. Its only workspace dependency is `sc-storage`, whose contract it implements. `sc-runtime`, `sc-config`, `sc-transport`, and `sc-command` do not depend on it. Template `store-sqlite` depends on it and on `sc-storage`, and depends on sqlx only for the migrations that create its schema; this crate stays its writer. Amended 2026-12-07. Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5, option A; REQ-RUN-0339).
2. There is no `StorageBackend`, no `sc-runtime-db`, and no `sc-runtime-db-fsqlite`. Documents under `docs/sc-runtime-db/` and `docs/sc-runtime-db-fsqlite/` are withdrawn. `docs/sc-runtime-db-sqlite/` is rewritten by sprint `b-1` to this contract. `sc-runtime-db-sqlx` is the Postgres and MySQL adapter of the same `sc-storage` contract ([ADR-RUN-0023](../../architecture.md) point 3), and `docs/sc-runtime-db-sqlx/` is its crate doc. Template `store-sqlite` uses sqlx only to run its migrations, not as a SQL layer or a storage adapter. Amended 2026-12-07. Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5, option A; REQ-RUN-0339).
3. `SqliteWriter::execute` enqueues. The writer thread is the only rusqlite caller. Contiguous executes share one savepoint inside one `BEGIN IMMEDIATE` transaction. Each caller is answered only after that transaction commits. A `transaction` closure runs alone on that thread and is not folded into another caller's batch.
4. `yield_now` is the drain. `sleep`, `sleep_until`, and `block_on` are not. A `std::sync::Mutex` guard is not held across `.await` ([ADR-RUN-0011](../../architecture.md)).
5. The crate declares no `sc_error::error_codes!` enum. A writer or read-lane failure crosses crates as `sc_error::Error` carrying an `sc-storage` `StorageError` code ([REQ-DBSQ-0028](../../sc-runtime-db-sqlite/requirements.md)). It is not `Box<dyn Error>` and not an observability `ErrorCode`. Amended 2026-12-27 (phase-m, decision D28).
6. The facade does not gain a `.db()` method and does not inspect the writer. A project that wants the actor depends on this crate itself. A second database is a second `SqliteWriter` the project constructs.
7. `SqliteWriter::open` takes a path and nothing else. The channel capacity, batch budget, write deadline, and shutdown join are the constants in the crate architecture. A production caller does not pass options.

### Rationale

The owner ruled on 2026-10-25 that the atm-core writer machine is copied into a library crate and not put behind a SQL trait shared with sqlx (Source). The atm-core path is measured, and a SQL layer that runs the same SQL on rusqlite and on Postgres is the portable query layer that ADR-RUN-0301 rejects.

### Consequences

Positive: projects get the measured atm-core writer as a library crate. Negative: template `store-sqlite` queries are no longer checked at compile time, `libsqlite3-sys` is linked through both rusqlite and sqlx, and the crate gains the `sc-error` dependency (2026-12-27).

Sprint `b-1` lands the crate, its boundary manifest, and the rewritten crate doc. Phase-h moves template `store-sqlite`'s queries off sqlx onto this crate through `sc-storage`; the cost is that its queries are no longer checked at compile time. Amended 2026-12-07. Phase-j applies its schema through sqlx migrations, so `store-sqlite` links `libsqlite3-sys` through both rusqlite and sqlx; Rand accepted this risk on 2026-12-19, with one lockfile pin and CI failing when the two disagree. Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5, option A; REQ-RUN-0339). This sprint does not add a Postgres store. `store-postgres` is sprint `b-5`. `store-mysql` is sprint `b-6`. Amended 2026-10-25.

### Alternatives Considered

Amended 2026-12-07: this section names the alternative the Context already rejects.

- A `StorageBackend` whose `execute` and `query` run the same SQL on rusqlite and on Postgres. Rejected because it is the portable query layer that [ADR-RUN-0301](../../architecture.md) rejects, and because the owner ruled the atm-core writer must not sit behind a SQL trait shared with sqlx.
- Template `store-sqlite` on the sqlx SQLite driver. Rejected in phase-h because it gives up the measured atm-core writer ([ADR-RUN-0023](../../architecture.md) Alternative 2).

### Related Documents

- [ADR-RUN-0301](../../architecture.md) points 1–7.
- [ADR-RUN-0011](../../architecture.md).
- [REQ-RUN-0001](../../requirements.md), [REQ-RUN-0005](../../requirements.md), [REQ-RUN-0308](../../requirements.md).
