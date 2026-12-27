# sc-runtime-db-sqlite

SQLite adapter for the [`sc-storage`](https://crates.io/crates/sc-storage)
contract, built on `rusqlite` with a bundled SQLite.

`SharedDb` owns one serial writer connection and a bounded pool of reader
connections. It implements the `sc-storage` `Reader<T>`, `Writer<T>` and
`Transactional` ports (async, with the `async` feature) and the matching
`sc_storage::sync` ports (with the `sync` feature).

- Transactions hand out an exclusive `SqliteTx`, commit on `Ok`, roll back on
  `Err`, and make at most five attempts when the producer returns `STO.CONFLICT`.
- Failures return `sc_error::Error`. Match `sc_storage::StorageError::of(&error)`
  to classify them. A full queue can be retried. If an accepted write times out,
  inspect the database before retrying because the write may already have committed.
- `SqlReader::query` and `SqlWriter::execute` run raw SQL with positional
  parameters inside a transaction. `query` refuses anything SQLite does not
  report as read-only; PRAGMA, ATTACH/DETACH and transaction or savepoint
  control are refused in both.
- `SharedDb::apply_schema` runs application-owned SQL on the writer connection;
  use `IF NOT EXISTS` so it can be repeated.
- Observability: implement `SqliteObservability` to receive
  `SqliteObservabilityEvent`s; `SharedReadPoolConfig` configures the reader
  pool, and `ReaderLanesMetricsSnapshot` / `ReaderLaneMetricsSnapshot` expose
  reader metrics.
- Constructors (`SharedDb::new`, `open_in_memory_with_observability`) do
  blocking SQLite I/O, even with the `async` feature.

## Example

Requires `sc-error`, `sc-storage`, `sc-runtime-db-sqlite` and `tokio` (with `macros` and
`rt-multi-thread`) as dependencies.

```rust
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_error::Error;
use sc_storage::{Reader, StorageRow, StorageValue, Writer};
use std::sync::Arc;

struct Note {
    id: i64,
    body: String,
}

impl StorageRow for Note {
    const TABLE: &'static str = "notes";
    const COLUMNS: &'static [&'static str] = &["id", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        Ok(vec![
            StorageValue::Integer(self.id),
            StorageValue::Text(self.body.clone()),
        ])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match <[StorageValue; 2]>::try_from(values) {
            Ok([StorageValue::Integer(id), StorageValue::Text(body)]) => Ok(Self { id, body }),
            _ => Err(sc_storage::codes::invalid("bad notes row")),
        }
    }
}

struct Quiet;

impl SqliteObservability for Quiet {
    fn emit(&self, _event: SqliteObservabilityEvent) -> Result<(), Error> {
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let db = SharedDb::new(
        "notes.sqlite3",
        Arc::new(Quiet),
        SharedReadPoolConfig::default(),
    )?;
    db.apply_schema("CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")?;

    db.upsert(&Note { id: 1, body: "hello".into() }).await?;
    let note: Option<Note> = db.get(&[StorageValue::Integer(1)]).await?;
    assert_eq!(note.map(|n| n.body), Some("hello".to_string()));
    Ok(())
}
```

## Features

- `async` (default): async `Reader`/`Writer`/`Transactional` ports on
  `SharedDb`, and the async `SqliteTx`, `SqlReader`, `SqlWriter` at the crate root.
- `sync`: the same ports for plain native callers via `sync::{SqliteTx,
  SqlReader, SqlWriter}` and `sc_storage::sync`. Call blocking transactions
  from a native thread, never from an async runtime worker. With `sync` alone,
  these types are also re-exported at the crate root; with both features the
  root types are the async ones.
- `test-util`: internal test fixtures; not for application use.

At least one of `async` or `sync` must be enabled.

## MSRV

Rust 1.98.1.

## License

MIT
