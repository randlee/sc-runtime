# sc-runtime-db-sqlx

PostgreSQL and MySQL adapters for the [`sc-storage`](https://crates.io/crates/sc-storage)
async storage contract, built on [SQLx](https://crates.io/crates/sqlx) 0.9.

- `PostgresStore` / `PostgresTx` (feature `postgres`)
- `MySqlStore` / `MySqlTx` (feature `mysql`)

Each store wraps a pool you create and own (`PostgresStore::new(PgPool)`,
`MySqlStore::new(MySqlPool)`); the crate never creates its own pool. Stores
implement the `sc-storage` `Reader`, `Writer` and `Transactional` traits, and
transactions run `SERIALIZABLE` with at most five attempts on a write conflict.
Failures return `sc_error::Error`. Inspect `sc_storage::StorageError::of(&error)`
to decide whether to retry. A pool deadline returns `STO.TIMEOUT` to the caller
without replaying the transaction.

Tables remain your responsibility. Text primary or unique keys must use a
bytewise, no-padding uniqueness collation so keys differing by case or trailing
spaces stay distinct.

MySQL requires 8.0 or newer: `LIKE` filters use the `utf8mb4_0900_as_ci`
collation.

## Example

Add `sc-error`, `sc-runtime-db-sqlx`, `sc-storage` and `sqlx` (with its `postgres` and
`runtime-tokio` features) to your dependencies.

```rust
use sc_runtime_db_sqlx::PostgresStore;
use sc_storage::{Reader, StorageRow, StorageValue, Writer};
use sqlx::postgres::PgPoolOptions;

struct Note {
    id: i64,
    body: String,
}

impl StorageRow for Note {
    const TABLE: &'static str = "notes";
    const COLUMNS: &'static [&'static str] = &["id", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, sc_error::Error> {
        Ok(vec![
            StorageValue::Integer(self.id),
            StorageValue::Text(self.body.clone()),
        ])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, sc_error::Error> {
        match values.as_slice() {
            [StorageValue::Integer(id), StorageValue::Text(body)] => Ok(Note {
                id: *id,
                body: body.clone(),
            }),
            _ => Err(sc_storage::codes::invalid("unexpected note row")),
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect("postgres://user:pass@localhost/app")
        .await?;
    let store = PostgresStore::new(pool);

    let note = Note { id: 1, body: "hello".into() };
    store.upsert(&note).await?;
    let found: Option<Note> = store.get(&[StorageValue::Integer(1)]).await?;
    assert_eq!(found.map(|n| n.body), Some("hello".to_string()));
    Ok(())
}
```

## Features

| Feature    | Default | Enables                                                          |
|------------|---------|------------------------------------------------------------------|
| `postgres` | yes     | `PostgresStore`, `PostgresTx`; SQLx Postgres driver, rustls TLS  |
| `mysql`    | no      | `MySqlStore`, `MySqlTx`; SQLx MySQL driver, RSA auth, rustls TLS |

## MSRV

Rust 1.98.1.

## License

MIT
