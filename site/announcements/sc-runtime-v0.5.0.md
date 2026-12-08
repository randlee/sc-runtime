# sc-runtime v0.5.0 — A Storage Contract, a Rebuilt Scheduler, and Three New Crates

**Released:** December 8, 2026 · **Tag:** `v0.5.0` · **Previous:** `v0.4.0` (December 3, 2026)

[Changelog](https://github.com/randlee/sc-runtime/blob/main/CHANGELOG.md) · [Release notes](https://github.com/randlee/sc-runtime/releases/tag/v0.5.0)

```toml
sc-runtime    = "0.5.0"
sc-config     = "0.5.0"
sc-transport  = "0.5.0"
sc-command    = "0.5.0"
sc-storage    = "0.5.0"
sc-invoke     = "0.5.0"
monty-invoke  = "0.5.0"
sc-cron       = "0.5.0"
```

All published crates share one version. Update them together; pre-1.0, a minor bump may break the API — and this one does. `sc-storage`, `sc-invoke` and `monty-invoke` are new to crates.io at 0.5.0.

---

## Rust Product Developer — storage is a contract now, and the scheduler sits on top of it

**As a Rust product developer, I want a batteries-included runtime for CLI, MCP, SQL/SQLite, daemon and web-server plug-ins, so that I don't re-implement tokio setup, storage, shutdown and retry in every SC tool.**

`sc-storage` is the center of this release. The legacy async/blocking trait families are gone: `Storage`, `StorageQuery`, `AtomicStorage` and the transaction-driver usage they implied are replaced by `Reader<T>`, `Writer<T>`, `Tx` and `Transactional`, with matching `sc_storage::sync` traits for synchronous callers, and the `blocking` feature renamed to `sync` (default stays `async`). Bounded typed queries arrive as `Query`, `Filter`, `Op` and `Dir`; `like` is ASCII case-insensitive in every adapter while keys, equality and ordering stay binary, and a NULL key value is refused instead of stored. A `conformance` module lets an adapter be tested against the contract rather than against its own behaviour.

Two adapter families implement it. `sc-runtime-db-sqlite` gains `SqliteTx` with raw SQL through `SqlReader` and `SqlWriter`, a `sync` module, and reader-lane metrics snapshots (`ReaderLaneMetricsSnapshot`, `ReaderLanesMetricsSnapshot`). `sc-runtime-db-sqlx` gains `PostgresStore`/`PostgresTx` under the default `postgres` feature and `MySqlStore`/`MySqlTx` under `mysql`; MySQL requires 8.0 or later because the adapter uses `utf8mb4_0900_as_ci`. `StorageRow` stays the shared row-description and codec contract across all three.

`sc-cron` is rebuilt as a thin scheduler over that contract. The 0.4 scheduler, hook protocol, worker and Monty host APIs are removed; the public surface is `Cron<S>` — `new`, `with_log`, `with_clock`, `with_max_schedules`, `add`, `list`, `remove`, `set_enabled`, `trigger`, `run` — with `CronExpr`, `Schedule`, `NewSchedule`, `ScheduleId`, `CronError`, `CronApp`, `LogLevel`, `Clock` and `Timestamp`. Schedules are rows of `sc_cron_schedules` (`id`, `name`, `body`) in whatever `sc-storage` adapter you provide, and jobs run through `sc-invoke` invokers, so sc-cron depends on no database engine and inherits durability from the store you chose. Databases created by sc-cron 0.4.x are unsupported and no migration is provided — recreate them. The separate `sc-cron-commands` crate is removed.

One more break on the config side: `sc-config`'s `Loader` is no longer public. Use `load(app)` for the standard preset, or compose `Layers` with explicit `FileSource` and `EnvSource` values when you need a caller-selected directory and environment.

---

## Plugin Author — invocation is a published contract, not glue between crates

**As a plugin author, I want stable, separately-published leaf contracts, so that I can depend on the transport or config layer without dragging the whole runtime into my crate.**

`sc-invoke` ships its first release: async invocation contracts (`Job`, `JobKind`, `Env`, `Output`, `Invoker`, `Invokers`, `InvokeError`, `ErrorKind`, `MAX_OUTPUT_BYTES`) with `ProcessInvoker` and `PythonInvoker` included. `monty-invoke` ships alongside it, running Monty scripts as an `sc-invoke` invoker with host functions exposed through `HostCtx` and `HostFn`. Both are independent of any database, which is what lets sc-cron schedule them over any storage adapter.

`sc-record-attr` is a small but necessary first publish: a no-op `sc_lint` attribute macro that `sc-storage` depends on under the name `sc-lint-attributes`, so storage record annotations compile for consumers pulling from crates.io rather than a workspace. It is transitional by design — it goes away once a `sc-lint-attributes` release provides `record(...)`.

---

## Template / CI Integrator — the generated daemon moves to the new scheduler

**As a team lead starting a new SC tool, I want a generated project skeleton that is already lint-clean and just-ready, so that "new repo" does not mean "new drift".**

The generated template is wired to the rebuilt `sc-cron` and its daemon compiles and runs against it, so a new project starts on the storage-backed scheduler instead of the removed 0.4 hook protocol. Because the template shares the same crate versions as the runtime, the breaking changes above land in a generated project as compile errors at the boundary you own, not as runtime surprises.

Publication is now an eleven-crate ordered train: sc-config, sc-transport, sc-command, sc-runtime, sc-record-attr, sc-storage, sc-runtime-db-sqlite, sc-runtime-db-sqlx, then sc-invoke (9), monty-invoke (10) and sc-cron (11). Every published crate carries a crates.io README plus keywords and categories, so the docs.rs and crates.io listings are no longer stubs.

---

## Observability Consumer — storage concurrency you can see

**As a developer instrumenting an SC component, I want logging built into the runtime and an opt-in path to OpenTelemetry, so that I get consistent logs by default and OTLP export only when my deployment has a collector.**

The logging surface is unchanged in 0.5.0. What is new is a measurement surface for the storage layer: the SQLite adapter exposes reader-lane metrics snapshots, so a component that cares about read concurrency can report lane occupancy from the adapter instead of inferring it from latency.

---

## Fleet operator / SRE — cron no longer owns a database

**As a fleet operator, I want scheduled work to live in the store my deployment already runs, so that I have one backup, one migration path and one place to look when a job doesn't fire.**

That is now literally true: `sc-cron` stores schedules as rows in an `sc-storage` adapter and runs jobs through `sc-invoke`, and the crate depends on no database engine. On a host, that means your cron schedules are in your SQLite file, your PostgreSQL database or your MySQL 8.0+ database — not in a private format beside them. The cost is a hard cut: 0.4.x cron databases are unsupported with no migration, so plan a recreate rather than an upgrade.

---

## Skipped in this release

**Python Developer** — no Python-facing change is listed in the 0.5.0 changelog, so there is no section for that persona this time. The `sc-config` wheel from 0.4.0 is unaffected by the Rust-side `Loader` sealing in any way this release documents.

---

## Upgrading from v0.4.0

1. Replace `blocking` feature selections with `sync`, and `Storage`/`StorageQuery`/`AtomicStorage` usage with `Reader<T>`/`Writer<T>`/`Tx`/`Transactional`.
2. Move cron integration to `Cron<S>`; delete `sc-cron-commands`; recreate any 0.4.x cron database.
3. Replace `sc_config::Loader` with `load(app)` or an explicit `Layers` composition.
4. Update `sc-runtime-db-sqlx` users to the adapter's `postgres` (default) or `mysql` feature, and confirm MySQL 8.0+.
