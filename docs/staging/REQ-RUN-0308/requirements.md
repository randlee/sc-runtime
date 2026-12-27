# Requirement: Generated `store-sqlite` crate

**Status:** Active  
**Version:** 0.6.0
**Created:** 2026-09-19  
**Last Updated:** 2026-12-27
**Owner:** Rand Lee  

---

## REQ-RUN-0308: Generated `store-sqlite` crate

**Status:** Active  

### Requirement Statement

Amended 2026-12-07 (phase-h, [ADR-RUN-0023](../../architecture.md),
[ADR-RUN-0026](../../architecture.md)): the crate stores through
`sc-runtime-db-sqlite` and the `sc-storage` contract. Amended 2026-12-19
(phase-j, Rand's ruling on decision bead run-phase-j.5, REQ-RUN-0339): the
crate creates its schema through `sqlx` migrations in its `migrations/`
directory, and `sqlx` serves only those migrations.

`crates/store-sqlite` in a project rendered from `template/` is template
code that the project owns. The `sc-runtime` crate constructs nothing in it.
Its properties:

| Aspect | Requirement |
|---|---|
| Driver | depends on `sc-runtime-db-sqlite`, the SQLite adapter, and on `sc-storage`; its `sqlx` dependency serves only the migrations of the Schema row. Only a `store-*` crate has a direct `sqlx` dependency: `store-sqlite`, `store-postgres` and `store-mysql`. Amended 2026-10-25; amended 2026-12-07; amended 2026-12-19 |
| Connections | one `sc_runtime_db_sqlite::SharedDb` on the database file: its read pool serves reads, and its single writer connection serves every write. Amended 2026-12-07 |
| Journal mode | WAL (write-ahead logging) is turned on when the store is opened |
| Schema | the crate's `sqlx` migrations in its `migrations/` directory, which create the widget table, are applied when the store is opened, inside the one table management function of REQ-RUN-0333. Amended 2026-12-07; amended 2026-12-19 |
| Queries | go through the `sc-storage` `Reader`, `Writer` and `Transactional` traits on the `SharedDb`, except a named custom query (REQ-SCR-0002, REQ-SCR-0011), whose raw SQL runs through the `sc-runtime-db-sqlite` seam (REQ-RUN-0333): a write calls `SqlWriter` on the `SharedDb` transaction, and a read calls `SqlReader` inside `SharedDb::read_snapshot_async` on the read pool, never on the writer connection. In `store-postgres` and `store-mysql` a named custom query runs through the raw SQL methods of REQ-DBSX-0004 instead. The crate uses no `sqlx` query macros. Amended 2026-12-07; amended 2026-12-23 |
| Widget id | a new widget's id is a UUID v4 generated in Rust. Amended 2026-12-07 |
| Public API | `open(cfg) -> Result<Store>`, which opens the `SharedDb` and applies the `sqlx` migrations, plus typed async functions (for the example: insert a widget, fetch a widget). Amended 2026-12-07; amended 2026-12-19 |
| Callers | A two-store layout: the adaptor depends on each `store-*` crate whose rows it moves, and `service` depends on the adaptor. A one-store layout has no adaptor, and `service` depends on that store. `daemon` and `cli` do not depend on a store crate. REST handlers, MCP tools, and the CLI never call a store crate. Amended 2026-10-25 |

Amended 2026-12-07: the rows for `sqlx.toml` and its URL variable and for
offline query data in `.sqlx/` are removed; the crate has neither.

Custom concurrency code is a write actor, a queue, or any other thread,
task or channel that the crate defines to order its own reads and writes.
The `SharedDb` writer in `sc-runtime-db-sqlite` is the whole concurrency
mechanism. Amended 2026-12-07.

OPEN: the size of the `SharedDb` read pool and whether the generated
project makes it configurable are not stated. Amended 2026-12-07.

Amended 2026-12-27 (phase-m, ANC-002, ANC-005, architect decision D2): the
hand-written `StoreError`/`StoreCode` pair is replaced by the store's
`sc_error::error_codes!` enum. Amended 2026-12-27 (phase-m pass 2, architect
decision D27): this paragraph follows [ADR-RUN-0301](../ADR-RUN-0301/architecture.md)
point 2. The generated schema crate owns that enum, `StoreError`. `open` takes
an `OpenConfig` and returns `sc_error::Error` on failure. `OpenConfig`
carries `target: StoreTarget`; `StoreTarget` is `SqlitePath(PathBuf)`,
`PostgresUrl(String)` or `MysqlUrl(String)`, constructed with
`OpenConfig::sqlite`, `OpenConfig::postgres` or `OpenConfig::mysql`, and a
store's `open` accepts only its own variant. The codes are `Connection`,
`Query`, `Migration`, `NotFound`, `Conflict`, `Unavailable` and
`Membership`; each variant holds plain values only, and the
recovery text is an sc-error hint of the code, not a `remediation` method.
`Unavailable` is the only retryable code. `Membership` names
`membership.toml` and the engine, table and column rule. The driver error is the `sc_error::Error` source,
so no public signature names a driver type. The adaptor calls `read_rows` and
`write_rows` on `EngineStore`. Those calls reject more than 10_000 rows or a
payload over 1 MiB. `RowRecord.payload` is UTF-8 JSON whose keys are column
names. Amended 2026-10-26.
How the application chooses the `SqlitePath` file path (a config key, or a default under
`<instance-root>`) is not stated. `<instance-root>` is the per-application,
per-user directory resolved by sc-transport, or an explicitly supplied path;
its default location is undecided
([REQ-TRN-0002](../../sc-transport/requirements.md)).

**MUST statements:**

- `crates/store-sqlite` MUST match the store-sqlite property table.

**MUST NOT statements:**

- `crates/store-sqlite` MUST NOT contain custom concurrency code.

### Rationale

SQLite allows one writer at a time. `sc-runtime-db-sqlite` is a copy of the
measured atm-core writer: one write connection plus a read pool, with WAL on
([ADR-RUN-0023](../../architecture.md)). Using it through the `sc-storage` contract
([ADR-RUN-0026](../../architecture.md)) keeps this crate free of concurrency code.
`sqlx` migrations give SQLite the schema mechanism that `store-postgres` and
`store-mysql` already use (REQ-RUN-0339). The migrations are embedded at
build time and need no build-time database, so the crate builds in CI and on
a fresh clone with no offline query data. Amended 2026-12-19. Amended
2026-12-23 (phase-l, owner ruling R2): named custom queries (REQ-SCR-0002,
REQ-SCR-0011) let a script run raw SQL in the same transaction as typed
calls, through the `SqlReader` and `SqlWriter` seam of
`sc-runtime-db-sqlite` (REQ-DBSQ-0101). A named read runs in
`SharedDb::read_snapshot_async` so it never holds the single writer
connection; `store-postgres` and `store-mysql` use the raw SQL methods of
REQ-DBSX-0004 (owner ruling, 2026-12-23). Every other write still goes
through the `sc-storage` `Writer` and `Transactional` traits. `store-postgres` and
`store-mysql` keep `sqlx`, each with its own URL variable. Amended 2026-12-07.

### Success Criteria

1. In a generated project, with no database URL variable set and no
   `.sqlx/` directory, `cargo build -p <project>-store-sqlite` exits 0.
   The template workspace, before sprint `b-8` renders the package name,
   builds `-p store-sqlite --manifest-path template/Cargo.toml`. Amended
   2026-10-25; amended 2026-12-07.
2. A test opens a `Store` on a tempdir database and issues at least 100
   inserts from concurrently running tasks; every insert returns `Ok`, none
   fails with a busy or locked error, and a count query then returns the
   number inserted.
3. A test opens a `Store` on an empty tempdir database and asserts the widget
   table exists afterwards (the migrations were applied), and that
   `PRAGMA journal_mode` returns `wal`. Amended 2026-12-07; amended 2026-12-19.
4. `template/crates/store-sqlite` in the `randlee/sc-runtime` repository, and
   `crates/store-sqlite` in a freshly rendered project, contain a
   `migrations/` directory, no `sqlx.toml` and no `.sqlx/` directory.
   Amended 2026-12-07; amended 2026-12-19.
5. `cargo metadata` in the generated project shows `sqlx` as a direct
   dependency of each rendered `store-sqlite`, `store-postgres` or
   `store-mysql` crate, and of no other generated crate. Amended 2026-10-25;
   amended 2026-12-07; amended 2026-12-19.
6. Inspect the source: every insert, update or delete in the crate calls the
   `sc-storage` `Writer` or `Transactional` traits on its `SharedDb`, except
   a write in a named custom query, which calls `SqlWriter::execute` on a
   `SharedDb` transaction; every named custom read calls `SqlReader` inside
   `SharedDb::read_snapshot_async` and none runs on a `SharedDb` transaction; and the crate defines no writer thread, channel
   or queue. Amended 2026-12-07; amended 2026-12-23.

### Dependencies

**Related:**

- REQ-RUN-0333
- REQ-RUN-0339
- REQ-SCR-0002
- REQ-SCR-0011
- REQ-DBSQ-0101
- REQ-DBSX-0004
- ADR-RUN-0023
- ADR-RUN-0026
