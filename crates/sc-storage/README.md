# sc-storage

Engine-neutral typed row storage contract for the sc-runtime workspace. It
defines how a Rust type describes a table (`StorageRow`), how rows are read,
written and transacted (`Reader`, `Writer`, `Transactional`, `Tx`), how they
are selected (`Query`, `Filter`, `Dir`, `Op`), and the shared value and error
types (`StorageValue`, `StorageError`). Failures return `sc_error::Error`.
Use `StorageError::of(&error)` to inspect a storage code and its retry policy.
 A `sync` module
mirrors the async traits for blocking engines, and a `conformance` module ships
reusable suites that adapters run to prove they honour the contract.

This crate contains no database engine. Adapters live in the sibling crates
`sc-runtime-db-sqlite` and `sc-runtime-db-sqlx`.

## Example

```rust
use sc_storage::{codes, Dir, Filter, Query, StorageRow, StorageValue, Writer};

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
            [StorageValue::Integer(id), StorageValue::Text(body)] => {
                Ok(Self { id: *id, body: body.clone() })
            }
            _ => Err(codes::invalid("unexpected note columns")),
        }
    }
}

// Works against any adapter that implements the `Writer` contract.
async fn replace_note<W: Writer<Note>>(store: &W, note: &Note) -> Result<Vec<Note>, sc_error::Error> {
    store.upsert(note).await?;
    let query = Query::new(Filter::all().ge("id", StorageValue::Integer(0)))
        .order("id", Dir::Asc)
        .limit(10);
    store.select(&query).await
}
```

## Features

- `async` (default): async `Reader`, `Writer`, `Transactional` and `Tx` at the
  crate root (enables `async-trait` and `futures`).
- `sync`: blocking equivalents under `sc_storage::sync`.
- `conformance`: the `sc_storage::conformance` suites for adapter authors.

## MSRV

Rust 1.98.1.

## License

MIT
