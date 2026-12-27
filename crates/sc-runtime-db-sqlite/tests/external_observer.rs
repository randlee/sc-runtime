#![cfg(any(feature = "async", feature = "sync"))]
//! This integration crate can name only the adapter's public facade.
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::compat::StorageError;
use std::sync::Arc;

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}

#[test]
fn public_observer_and_constructors_are_usable_downstream() -> Result<(), StorageError> {
    let dir = tempfile::tempdir().expect("temporary database directory");
    let _: SharedDb = SharedDb::new(
        dir.path().join("external.sqlite"),
        Arc::new(Observer),
        SharedReadPoolConfig::default(),
    )?;
    let _: SharedDb = SharedDb::open_in_memory_with_observability(Arc::new(Observer))?;
    Ok(())
}

#[cfg(feature = "async")]
mod storage {
    use super::*;
    use sc_storage::{Reader, StorageRow, StorageValue, Writer};
    #[derive(Debug, PartialEq)]
    struct Row(i64);
    impl StorageRow for Row {
        const TABLE: &'static str = "external_row";
        const COLUMNS: &'static [&'static str] = &["id"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![StorageValue::Integer(self.0)])
        }
        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [StorageValue::Integer(id)] => Ok(Self(*id)),
                _ => Err(sc_storage::compat::new(
                    sc_storage::compat::StorageErrorKind::Other,
                    "TEST.ROW",
                    "expected one integer",
                    false,
                    "Supply one integer.",
                )),
            }
        }
    }
    #[tokio::test]
    async fn downstream_storage_uses_the_observer() -> Result<(), StorageError> {
        let dir = tempfile::tempdir().expect("temporary directory");
        let path = dir.path().join("rows.sqlite");
        rusqlite::Connection::open(&path)
            .expect("schema connection")
            .execute_batch("CREATE TABLE external_row (id INTEGER PRIMARY KEY)")
            .expect("consumer schema");
        let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default())?;
        db.upsert(&Row(7)).await?;
        assert_eq!(
            Reader::<Row>::select(&db, &sc_storage::Query::new(sc_storage::Filter::all())).await?,
            vec![Row(7)]
        );
        Ok(())
    }
}

#[test]
fn file_constructor_enables_wal() -> Result<(), StorageError> {
    let dir = tempfile::tempdir().expect("temporary database directory");
    let path = dir.path().join("wal.sqlite");
    let _db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default())?;
    let connection = rusqlite::Connection::open(path).expect("inspect database");
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("journal mode");
    assert_eq!(mode, "wal");
    Ok(())
}
