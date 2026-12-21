# Decision: One storage contract; SQLite writer and sqlx pool as adapters; cron as a consumer

**Status:** Active  
**Version:** 0.2.0  
**Created:** 2026-12-04  
**Last Updated:** 2026-12-19  
**Owner:** pyr  
**Decision Date:** 2026-12-04  

---

## ADR-RUN-0023: One storage contract; SQLite writer and sqlx pool as adapters; cron as a consumer

**Status:** Active  

### Context

Activated 2026-12-07, owner ruling (Rand approved the phase-h intent).

Amended by: ADR-RUN-0025/0026 (2026-12-06). ADR-RUN-0026 replaces the storage contract with `Reader`, `Writer` and `Transactional` (phase-h PRD).

Amended 2026-12-19 (phase-j, Rand's ruling on decision bead run-phase-j.5): a generated project creates its SQLite schema through sqlx migrations, as it does for Postgres and MySQL (ANC-027, REQ-RUN-0339), while the SQLite writer stays the rusqlite adapter.

Storage today takes three paths: a blocking SQLite writer, a separate SQLite store and database file inside sc-cron, and generated sqlx stores per engine. The PRD asks for one contract over SQLite, Postgres and MySQL (PRD-STO-1, PRD-STO-2); the atm-core SQLite writer is already measured (PRD-STO-3, PRD-STO-4); sqlx is an async library; and cron must run in the application database with no connection of its own (PRD-CRON-2 to PRD-CRON-4).

**Problem Statement:**

A consumer cannot change engine without changing its code, and cron rows cannot share the application database.

### Decision

1. `sc-storage` holds one storage contract, `Storage<T>`, which reads and writes `T`.
2. `sc-runtime-db-sqlite` is the SQLite adapter and is a copy of the atm-core writer.
3. `sc-runtime-db-sqlx` is the Postgres and MySQL adapter and uses sqlx.
4. Sync and async are separate traits, each behind its own cargo feature, and the sqlx adapter has no sync form.
5. The application creates and updates its tables from one management point. For SQLite, the schema is applied by sqlx migrations held in the `migrations/` directory of the generated `store-sqlite` crate, and those migrations run inside the one table management function of REQ-RUN-0333. `sc-runtime-db-sqlite` (rusqlite) stays the SQLite writer; sqlx carries only the migrations. Amended 2026-12-19. As option A of run-phase-j.5 states, this amends ADR-RUN-0012 point 1 and ADR-RUN-0301 point 3, which say the generated `store-sqlite` has no sqlx dependency.
6. `sc-cron` is a consumer of `Storage<T>` and opens no database of its own.

### Rationale

One contract lets a consumer change engine without changing its code and lets cron share the application's database. Copying atm-core reuses a measured SQLite design, and sqlx already serves Postgres and MySQL. Applying the SQLite schema through sqlx migrations gives the three engines one schema mechanism (REQ-RUN-0339), without giving up the measured writer.

### Consequences

**Positive:**

- Cron rows live in the application's database.
- SQLite, Postgres and MySQL apply their schema through the same sqlx migrations mechanism.

**Negative:**

- A consumer of `sc-cron` must also choose an adapter.
- The generated `store-sqlite` links `libsqlite3-sys` through both rusqlite and sqlx, so the two must agree on one `libsqlite3-sys` version. Rand accepted this risk on 2026-12-19: one lockfile pin, and CI fails when the two disagree.

### Alternatives Considered

#### Alternative 1: Keep three storage paths

**Description:**

Leave the SQLite writer, the cron store and the sqlx stores as they are.

**Pros:**

- No migration.

**Cons:**

- Cron keeps a separate database.

**Why Rejected:**

It meets neither the single contract nor the shared application database.

#### Alternative 2: sqlx for SQLite as well

**Description:**

Implement the SQLite adapter on the sqlx SQLite driver. (This is the storage adapter; sqlx migrations for the SQLite schema are part of Decision 5.)

**Pros:**

- One client library for three engines.

**Cons:**

- Gives up the measured atm-core writer.

**Why Rejected:**

The PRD brings in the atm-core writer for SQLite (PRD-STO-3, PRD-STO-4).

### Related Documents

- REQ-RUN-0333 (one table management function), in `docs/requirements.md`.
- [REQ-RUN-0339](../REQ-RUN-0339/requirements.md), [REQ-RUN-0308](../REQ-RUN-0308/requirements.md).
- Phase J anchor ANC-027 (#437) in `docs/plans/phase-j/anchors.md`; decision bead run-phase-j.5.
