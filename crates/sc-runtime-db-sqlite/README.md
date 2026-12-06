# sc-runtime-db-sqlite

SQLite substrate copied from atm-core `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`.
The imported tree is sc-runtime commit `4aee24a`, formatted by `b98c850`.
The public facade contains `SharedDb`, `SharedReadPoolConfig`,
`SqliteObservability`, `SqliteObservabilityEvent` and
`SqliteObservabilityOutcome`.

`SharedDb::new` opens a file database with one writer and a bounded reader pool.
`SharedDb::open_in_memory_with_observability` opens a shared-memory database.
With the default `async` feature, `SharedDb` implements `Storage<T>` for
`read`, `read_all` and `write`, and `StorageQuery<T>` for `read_where`,
`count` and `delete`, plus `AtomicStorage` for caller-driven atomic units.
The `blocking` feature provides `BlockingStorage<T>`, `BlockingStorageQuery<T>`
and `BlockingAtomicStorage` through native channels; callers need no runtime.
Use a native caller thread for blocking transactions, never a writer thread or
an async runtime worker. `SharedDb::apply_schema` applies application-owned SQL
on the same serial writer connection; `IF NOT EXISTS` statements can be repeated.
The implementation modules are private.

Source provenance, dependencies and all approved differences from the copy are
listed in [the architecture document](../../docs/sc-runtime-db-sqlite/architecture.md).
