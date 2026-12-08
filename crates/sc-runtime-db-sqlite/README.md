# sc-runtime-db-sqlite

SQLite substrate copied from atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.
The imported tree is sc-runtime commit `4aee24a`, formatted by `b98c850`.
The public facade contains `SharedDb`, `SharedReadPoolConfig`,
`SqliteObservability`, `SqliteObservabilityEvent`, `SqliteObservabilityOutcome`,
`ReaderLaneMetricsSnapshot` and `ReaderLanesMetricsSnapshot`, with the
feature-gated transaction ports described below.

`SharedDb::new` opens a file database with one writer and a bounded reader pool.
`SharedDb::open_in_memory_with_observability` opens a shared-memory database.
With the default `async` feature, `SharedDb` implements `Reader<T>`,
`Writer<T>` and `Transactional`, with an exclusive `SqliteTx` handle.
The `sync` feature provides the same ports to plain native callers; enable both
features to use root async ports alongside `sc_storage::sync` and this crate's
`sync::{SqliteTx, SqlReader, SqlWriter}`. Transactions make at most five attempts
on `Conflict`, rolling back before retry. Raw `query` and `execute` bind positional
parameters on the same handle as typed operations and share its terminal outcome.
`SqlReader::query` checks SQLite's statement read-only flag before execution and
refuses writes, including `DELETE ... RETURNING`. `SqlWriter::execute` is the
write port.
External writer-lock contention returns a non-retryable `Timeout` without replay.
A confirmed rollback returns the producer's original error; an uncertain rollback
returns a non-retryable terminal error.
Use a native caller thread for blocking transactions, never a writer thread or
an async runtime worker. `SharedDb::apply_schema` applies application-owned SQL
on the same serial writer connection; `IF NOT EXISTS` statements can be repeated.
The implementation modules are private.

Historical copy provenance, dependencies and departures are described in
[the architecture document](../../docs/sc-runtime-db-sqlite/architecture.md).
The phase-H storage contract is defined by
[ADR-RUN-0026](../../docs/architecture.md#adr-run-0026-one-readerwriter-storage-contract-for-rusqlite-and-sqlx).

Phase-h adaptation (`run-4gev`) copies the revision-3 port from
`scratch/sc-storage` at `6857d945bd3a3fe01b2f4af7bbb5087b1ec56dd1` into
the current `src/ports/` module. It removes legacy traits, value/error conversions
and old statement descriptors; changes local feature glue from `blocking` to `sync`;
keeps independent reads on the existing reader pool and ordinary upserts/deletes
on the copied writer; installs raw SQL authorization at the native connection
boundary; and adapts `writer/ops.rs` to the row/query contract. The async and sync
ports share one implementation body. SQL quoting and raw authorization live in
`src/sql/`, shared by the port and worker layers. The native transaction bridge
retains per-statement savepoints and the actual commit or rollback outcome.
Files in `src/copied/` are unchanged. The native conformance and regression tests use real temporary/shared-memory SQLite databases.

Raw SQL refuses PRAGMA, ATTACH/DETACH and transaction/savepoint control in both
query and execute. These commands can escape rollback or change native connection
state. The owned transaction installs the authorizer at the mutable connection
boundary, activates its policy only during raw prepare/use, and clears it before
returning to the copied batch path on success, error or a recovered unwind.
