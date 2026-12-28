# Decision: One store crate per database backend

**Status:** Active  
**Version:** 1.5.0
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** Rand Lee  
**Decision Date:** 2026-09-19  

---

## ADR-RUN-0301: One store crate per database backend

**Status:** Active  

### Context

Amended 2026-12-27 (decision D90): store operations (`read_rows`, `write_rows`, `insert`, `get`, `delete`, `probe`) return sc-storage's `STO.*` errors unchanged; `StoreUnavailable` (`STORE.UNAVAILABLE`) and `is_retryable` are removed; connect and migrate errors carry the driver's message with URL credentials redacted and attach no source.

Amended 2026-12-27 (phase-m P6, architect decision D55): `StoreError` declares the classes `NOT_FOUND`, `CONFLICT` and `UNAVAILABLE`; its colliding rows are renamed `RowNotFound`, `StoreConflict` and `StoreUnavailable`, with wire codes unchanged.

Source: sc-runtime design, 2026-09-19: one code path to SQL and the SQLite-plus-Postgres pairing stated by the owner; one crate per backend is a design recommendation forced by sqlx 0.9. Amended 2026-12-07 to the phase-h storage design ([ADR-RUN-0023](../../architecture.md), [ADR-RUN-0026](../../architecture.md)): each store reaches its engine through an `sc-storage` adapter.

SC projects commonly pair SQLite (fast local traffic) with Postgres (a shared
aggregate across hosts), with different schemas and roles. Phase-h puts every
store behind the `sc-storage` contract: `sc-runtime-db-sqlite` is the SQLite
adapter on rusqlite, and `sc-runtime-db-sqlx` is the Postgres and MySQL adapter
on sqlx ([ADR-RUN-0023](../../architecture.md) points 1 to 3). The two adapters have
different dependency sets and no store needs offline query data or a
`sqlx.toml`, so the stores build in one workspace.
Amended 2026-12-07.

**Problem Statement:** a project that pairs SQLite with Postgres or MySQL
needs each store to reach only its own engine, with no SQL string run on two
engines, and both stores must build in one workspace. Amended 2026-12-07.

### Decision

1. A store MUST be one crate in the generated project bound to exactly one
   database engine through one `sc-storage` adapter:

   | | `store-sqlite` | `store-postgres` | `store-mysql` |
   |---|---|---|---|
   | Adapter | `sc-runtime-db-sqlite` (rusqlite) | `sc-runtime-db-sqlx`, feature `postgres` | `sc-runtime-db-sqlx`, feature `mysql` |
   | Schema | `migrations/`, embedded with `sqlx::migrate!` and run inside the one table management function of REQ-RUN-0333 (amended 2026-12-19) | `migrations/`, embedded with `sqlx::migrate!` | same as `store-postgres` |
   | Offline query data | none | none | none |
   | Default pool | read pool of N connections plus the one writer thread of `sc-runtime-db-sqlite`, WAL on | single pool | single pool |
   | Rendered package | `<project>-store-sqlite` | `<project>-store-postgres` | `<project>-store-mysql` |

   Amended 2026-12-07.

2. On a one-store layout, `EngineStore` is optional example code for a later
   pairing. The generated implementation stays in the store crate. `EngineStore`
   is not a published workspace trait. Where a store exposes it, the methods
   are `open`, `read_rows`, and `write_rows`, as the sprint `b-4` sample states
   them. `write_rows` replaces the named table: it clears the rows, then
   inserts the batch, so a second copy does not return `StoreConflict`. `OpenConfig`
   carries `target: StoreTarget`. `StoreTarget` is `SqlitePath(PathBuf)`,
   `PostgresUrl(String)`, or `MysqlUrl(String)`, constructed with
   `OpenConfig::sqlite`, `OpenConfig::postgres`, or `OpenConfig::mysql`. A
   store's `open` accepts only its own variant. Engine options stay in a URL's
   query until a second field is justified. The generated schema crate owns
   the store's `sc_error::error_codes!` enum, `StoreError` (amended
   2026-12-27, phase-m pass 2, architect decision D27), and a store's
   fallible functions return
   `sc_error::Error` (amended 2026-12-27, phase-m, ANC-002, ANC-005, architect
   decision D2; this replaces the hand-written `StoreError`/`StoreCode` pair).
   The codes are `Connection`, `Query`, `Migration`, `RowNotFound`, `StoreConflict`,
   and `Membership`; each variant holds plain values only.
   Store operations (`read_rows`, `write_rows`, `insert`, `get`, `delete`,
   `probe`) return sc-storage's `STO.*` errors unchanged. A code's recovery text is an
   sc-error hint, not a `remediation` method. `Membership` names
   `membership.toml` and the engine, table, and column rule. Connect and
   migrate errors carry the driver's message with URL credentials redacted
   and attach no source, so the schema crate's public signatures
   name no driver type.
   `RowRecord.table` is `TableName`. `RowRecord.payload` is UTF-8 JSON whose
   keys are column names, using the encoding table in the sprint `b-4` sample.
   `read_rows` and `write_rows` reject more than 10_000 rows or a payload over
   1 MiB. `EngineStore` is static dispatch. Amended 2026-10-27.
3. In the generated project, `store-postgres` and `store-mysql` depend on
   sqlx, directly and through `sc-runtime-db-sqlx`; `store-sqlite` depends
   on `sc-runtime-db-sqlite` and `sc-storage`, and on sqlx only for its
   migrations, with rusqlite staying its writer. Amended 2026-12-07. Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5, option A; REQ-RUN-0339). A two-store layout's adaptor depends
   on the `store-*` crates whose rows it moves, and `service` depends on the
   adaptor. A one-store layout has no adaptor, and `service` depends on that
   store. `daemon` and `cli` do not depend on `store-*`. Amended 2026-10-25.
4. A SQL query is written for one backend. No layer runs one SQL string on
   more than one engine. Stores in one application use the same schema or a
   similar schema, and one shared trait or a different trait per store
   ([REQ-RUN-0327](../../requirements.md), [REQ-RUN-0328](../../requirements.md)).
5. Store crates are template code owned by the project. `sc-runtime` MUST only
   call the project's stores closure and MUST NOT inspect its result.
6. The template adaptor (`template/crates/store-adaptor`), as consumer source,
   is the one place rows move between stores, including a local cache
   ([ADR-RUN-0305](../../architecture.md)). The sc-runtime crates and the framework
   crates do not move rows between stores. This repository does not contain a
   replication mechanism, an outbox, or a routing policy.
   Amended 2026-10-25 by [ADR-RUN-0305](../../architecture.md).
7. The layouts a new application can use are [REQ-RUN-0326](../../requirements.md).
   v0.1 generated the SQLite store only. Sprint `b-8` accepts the six layouts
   in that requirement. SQL Server is out of scope because sqlx has no driver
   for it. Amended 2026-10-25.

Open question: the value of N for the SQLite read pool is undecided.

### Rationale

The owner stated one code path to SQL and the pairing of SQLite with Postgres (Source, 2026-09-19). One crate per backend is forced by sqlx 0.9, and it keeps each store's dependencies to its own engine, so both stores build in one workspace.

### Consequences

Both backends can build in one workspace. Each service function uses
whichever store it needs. The SQLite default (many readers, one writer
thread) is correct under concurrency. Phase-h makes the atm-core batched
writer the SQLite default through `sc-runtime-db-sqlite`
([ADR-RUN-0012](../../architecture.md), [ADR-RUN-0023](../../architecture.md) point 2). The
cost is that store queries are not checked against the schema at compile time.
Amended 2026-12-07.

### Alternatives Considered

- A portable query layer that runs one query on several backends. Rejected
  because the stores have different schemas and roles. Amended 2026-12-07.
- One store crate with a cargo feature per backend. Rejected because the
  SQLite and sqlx adapters bring different dependency sets, and one crate per
  backend keeps each store's dependencies to its own engine. Amended 2026-12-07.
- The sqlx SQLite driver with a read pool plus a one-connection write pool as
  the SQLite default. Rejected in phase-h because it gives up the measured
  atm-core writer ([ADR-RUN-0023](../../architecture.md) Alternative 2). Amended
  2026-12-07; v0.1 had rejected the atm-core writer as custom code.

### Implementation

Enforced by the generated workspace's dependency edges, inspected with
`cargo metadata` per fixture ([REQ-RUN-0301](../../requirements.md)): `store-postgres` and
`store-mysql` depend on sqlx, and `store-sqlite` only for its migrations (Amended 2026-12-07; amended 2026-12-19); a two-store layout's adaptor depends on the `store-*` crates whose
rows it moves and `service` depends on the adaptor; a one-store layout has no
adaptor and `service` depends on that store; `arch-qa` review for points 4 to 6.
Amended 2026-10-25.

### Related Documents

- [REQ-RUN-0308](../../requirements.md): the generated `store-sqlite` crate.
- [REQ-RUN-0201](../../requirements.md): all three surfaces reach SQL through one service
  function.
- [REQ-RT-0003](../../sc-runtime/requirements.md): `sc-runtime` never inspects `Stores`.
- [ADR-RUN-0303](../../architecture.md): the full crate graph of a generated project.
- [ADR-RUN-0305](../../architecture.md): the consumer adaptor that moves rows between the two stores.

