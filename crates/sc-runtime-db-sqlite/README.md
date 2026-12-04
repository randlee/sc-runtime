# sc-runtime-db-sqlite

An unpublished SQLite implementation of `sc_storage::Storage<T>`. Consumers
implement `StorageRow` for their row types and create their tables before use.

Open the shared database during synchronous startup with
`SharedDb::new(path, observability, SharedReadPoolConfig::default())`.
`observability` is the caller's `Arc<dyn SqliteObservability>` adapter. The
returned handle implements the asynchronous `Storage<T>` trait when the
(default) `async` feature is enabled. Clones share its writer and reader pool.

```rust
use sc_runtime_db_sqlite::SharedDb;
use sc_storage::{Storage, StorageError, StorageRow};

async fn save<T: StorageRow>(db: &SharedDb, row: &T) -> Result<(), StorageError> {
    Storage::<T>::write(db, row).await
}
```

Use `Storage::<T>::read`, `read_all`, `write`, `read_where`, `count`, and
`delete` for typed operations. Composite keys keep their declared order;
identifiers are quoted and values are bound. Success follows the writer's
outer commit. Plain reads run on bounded reader workers, while writes use
one owned SQLite writer thread. Both paths await the copied worker interfaces.

`SharedDb::open_in_memory_with_observability(observability)` opens a unique
shared in-memory database. Its reader connections observe the same committed
rows as its writer. File readers are physically read-only; both reader paths
apply `query_only`, `trusted_schema`, and defensive connection settings.

The former name `async_impl::SqliteDatabase` is an alias for `SharedDb`, using
these same constructors. Construct handles before runtime request handling;
the constructors open native connections synchronously. Shutdown retains the
copied bounded completion waits.

Errors expose the copied `AtmError` code, message and textual cause through
`StorageError`. Original native error objects are not retained by this copy;
that restoration is tracked in `run-7y72.sqlite.33`.
