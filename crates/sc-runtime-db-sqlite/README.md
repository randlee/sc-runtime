# sc-runtime-db-sqlite

An unpublished MIT-licensed SQLite adapter for the `sc-storage` row contract.
The default `async` feature exports `async_impl::SqliteDatabase`; `blocking`
exports a native blocking database and the raw writer. Both features compile
together and share the same writer machinery.

Implement `StorageRow` for a consumer's row type, then open a database with
`SqliteDatabase::open(path, SqliteOpenOptions::default())`. The async handle
implements `Storage<T>` and the blocking handle implements `BlockingStorage<T>`:
read, read_all, write, read_where, count and delete. Table and column names are
quoted; values are bound. Composite keys retain their declared order. Schema
creation and a typed transaction handle are separate work.

One owned thread opens and owns the write connection. Typed writes, deletes
and raw requests enter its bounded Tokio channel. Single-row writes share a
savepoint within `BEGIN IMMEDIATE`; a failed group rolls back and replays
members separately. A raw transaction closure runs alone in its own batch.
Success replies follow the outer commit.

File databases use read-only worker connections for plain reads. `:memory:`
reads use the writer's connection, with no independent empty databases.
Connections enable foreign keys and apply the configured busy timeout; file
writers enable WAL. Options configure channel capacity (256), drain budget
(1 ms), write deadline (10 s per admission/reply phase), total read deadline
(10 s), readers (8), and busy timeout (5 s). A reader count or channel capacity of zero is an open error.

With `features = ["blocking"]`, raw SQL remains available:

```rust
use sc_runtime_db_sqlite::blocking::{SqlValue, SqliteWriter, SqliteWriterError};

fn main() -> Result<(), SqliteWriterError> {
    let writer = SqliteWriter::open(":memory:")?;
    writer.execute("CREATE TABLE note (id INTEGER PRIMARY KEY, body TEXT)", &[])?;
    let inserted = writer.execute(
        "INSERT INTO note (body) VALUES (?1)",
        &[SqlValue::Text("hello".to_owned())],
    )?;
    assert_eq!(inserted, 1);
    Ok(())
}
```

Take `SqliteDatabase::writer()` to mix raw and typed writes on one actor.
`SqliteWriter::open` creates a separate actor for raw-only callers. Clones of
either handle share ownership; dropping the last writer handle retains the
existing five-second bounded completion wait and detaches on timeout. Reader
workers are joined on shutdown. Avoid dropping the last owner on a runtime
worker while native work is in flight.

Blocking admission retries with waits of at most 5 ms. Admission expiry means
`QueueFull` (typed: retryable `Timeout` / `DBSQ.QUEUE_FULL`); no work was accepted.
After admission, a fresh write budget bounds the reply. `DeadlineExceeded`
means the write may have committed. Check before retrying a non-idempotent raw
write. `ChannelClosed` means the writer has exited. Async submissions and reads
await native workers without `spawn_blocking` or a worker Tokio runtime.

`execute` and `WriterConn::execute` reject row-returning statements. A raw
transaction body must use only its supplied `WriterConn`: calling back into
its own writer waits for that body to finish. The writer thread is named
`sqlite-writer:<file name>`.
