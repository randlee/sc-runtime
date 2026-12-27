#![cfg(any(feature = "async", feature = "sync"))]
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::compat::AdapterError as _;
use sc_storage::{StorageRow, StorageValue as V, compat::StorageError};
use std::sync::Arc;

#[derive(Debug, Clone)]
struct Keyed {
    key: V,
    n: i64,
}
impl StorageRow for Keyed {
    const TABLE: &'static str = "keyed";
    const COLUMNS: &'static [&'static str] = &["k", "n"];
    const KEY_COLUMNS: &'static [&'static str] = &["k"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![self.key.clone(), V::Integer(self.n)])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 2]>::try_from(values) {
            Ok([key, V::Integer(n)]) => Ok(Self { key, n }),
            _ => Err(sc_storage::codes::invalid("bad row")),
        }
    }
}
#[derive(Debug)]
struct Generated(V);
impl StorageRow for Generated {
    const TABLE: &'static str = "generated_keys";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![self.0.clone()])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        Ok(Self(
            values
                .into_iter()
                .next()
                .ok_or_else(|| sc_storage::codes::invalid("missing id"))?,
        ))
    }
}
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
fn fixture() -> SharedDb {
    let db = SharedDb::open_in_memory_with_observability(Arc::new(Observer)).unwrap();
    db.apply_schema("CREATE TABLE keyed(k TEXT PRIMARY KEY, n INTEGER CHECK(n>=0)); CREATE TABLE generated_keys(id INTEGER PRIMARY KEY)")
        .unwrap();
    db
}
fn row(key: V, n: i64) -> Keyed {
    Keyed { key, n }
}
fn native(error: &StorageError) -> &rusqlite::Error {
    std::error::Error::source(error)
        .expect("native failure source")
        .downcast_ref::<rusqlite::Error>()
        .expect("original SQLite error")
}
fn invalid(error: StorageError) {
    assert_eq!(error.adapter_code(), "STO.INVALID");
}

#[cfg(feature = "async")]
#[tokio::test]
async fn async_null_keys_are_refused_and_native_insert_errors_keep_sources() {
    use sc_storage::{Reader, Transactional, Tx, Writer};
    let db = fixture();
    assert_eq!(
        db.insert(&Generated(V::Null)).await.unwrap(),
        vec![V::Integer(1)]
    );
    invalid(db.upsert(&Generated(V::Null)).await.unwrap_err());
    invalid(
        <SharedDb as Reader<Keyed>>::get(&db, &[V::Null])
            .await
            .unwrap_err(),
    );
    invalid(
        <SharedDb as Writer<Keyed>>::delete(&db, &[V::Null])
            .await
            .unwrap_err(),
    );
    invalid(db.upsert(&row(V::Null, 1)).await.unwrap_err());
    let insert = |value: Keyed| {
        Transactional::transaction(&db, move |tx| {
            let value = value.clone();
            Box::pin(async move { Tx::insert(tx, &value).await.map(|_| ()) })
        })
    };
    invalid(insert(row(V::Null, 1)).await.unwrap_err());
    insert(row(V::Text("duplicate".into()), 1)).await.unwrap();
    let duplicate = insert(row(V::Text("duplicate".into()), 2))
        .await
        .unwrap_err();
    assert_eq!(
        native(&duplicate).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    );
    let check = insert(row(V::Text("key".into()), -1)).await.unwrap_err();
    assert_eq!(
        native(&check).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
    );
    db.apply_schema("DROP TABLE keyed").unwrap();
    let missing = insert(row(V::Text("key".into()), 1)).await.unwrap_err();
    assert!(native(&missing).to_string().contains("no such table"));
}

#[cfg(feature = "sync")]
#[test]
fn sync_null_keys_are_refused_and_native_insert_errors_keep_sources() {
    use sc_storage::sync::{Reader, Transactional, Tx, Writer};
    let db = fixture();
    assert_eq!(db.insert(&Generated(V::Null)).unwrap(), vec![V::Integer(1)]);
    invalid(db.upsert(&Generated(V::Null)).unwrap_err());
    invalid(<SharedDb as Reader<Keyed>>::get(&db, &[V::Null]).unwrap_err());
    invalid(<SharedDb as Writer<Keyed>>::delete(&db, &[V::Null]).unwrap_err());
    invalid(db.upsert(&row(V::Null, 1)).unwrap_err());
    let insert =
        |value: Keyed| Transactional::transaction(&db, |tx| Tx::insert(tx, &value).map(|_| ()));
    invalid(insert(row(V::Null, 1)).unwrap_err());
    insert(row(V::Text("duplicate".into()), 1)).unwrap();
    let duplicate = insert(row(V::Text("duplicate".into()), 2)).unwrap_err();
    assert_eq!(
        native(&duplicate).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
    );
    let check = insert(row(V::Text("key".into()), -1)).unwrap_err();
    assert_eq!(
        native(&check).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
    );
    db.apply_schema("DROP TABLE keyed").unwrap();
    let missing = insert(row(V::Text("key".into()), 1)).unwrap_err();
    assert!(native(&missing).to_string().contains("no such table"));
}
