#![cfg(any(feature = "async", feature = "sync"))]
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue as V};
use std::{path::Path, sync::Arc};

#[derive(Debug, Clone, PartialEq)]
struct Nullable {
    n: i64,
    value: String,
}
impl StorageRow for Nullable {
    const TABLE: &'static str = "nullable_keys";
    const COLUMNS: &'static [&'static str] = &["k", "n", "value"];
    const KEY_COLUMNS: &'static [&'static str] = &["k", "n"];
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(vec![
            V::Null,
            V::Integer(self.n),
            V::Text(self.value.clone()),
        ])
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Null, V::Integer(n), V::Text(value)]) => Ok(Self { n, value }),
            _ => Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.CODEC",
                "invalid test row",
                false,
                "Supply the declared row fields.",
            )),
        }
    }
}
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
fn fixture() -> (tempfile::TempDir, SharedDb, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nullable.sqlite");
    let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    db.apply_schema("CREATE TABLE nullable_keys(k TEXT,n INTEGER CHECK(n>=0),value TEXT,UNIQUE(k,n)); CREATE TABLE audit(n INTEGER); CREATE TRIGGER refuse BEFORE DELETE ON nullable_keys WHEN old.n=1 BEGIN INSERT INTO audit VALUES(old.n); SELECT RAISE(IGNORE); END;").unwrap();
    (directory, db, path)
}
fn row(n: i64, value: &str) -> Nullable {
    Nullable {
        n,
        value: value.into(),
    }
}
fn assert_refused(path: &Path, result: Result<(), StorageError>) {
    let connection = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM nullable_keys WHERE k IS NULL AND n=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1,
        "a refused replacement must not duplicate the full logical key"
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT value FROM nullable_keys WHERE k IS NULL AND n=1",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "old"
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM audit", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0,
        "refused replacement must roll back trigger writes"
    );
    let error = result.unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::Constraint);
    assert_eq!(error.code(), "DBSQ.SQLITE");
    assert!(!error.retryable());
    assert!(std::error::Error::source(&error).is_none());
}
#[cfg(feature = "async")]
#[tokio::test]
async fn refused_nullable_replacement_keeps_one_row_and_rolls_back_trigger() {
    use sc_storage::{Reader, Writer};
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, path) = fixture();
    db.upsert(&row(1, "old")).await.unwrap();
    db.upsert(&row(2, "keep")).await.unwrap();
    let result = db.upsert(&row(1, "refused")).await;
    assert_refused(&path, result);
    db.upsert(&row(2, "new")).await.unwrap();
    let mut rows = db
        .select(&sc_storage::Query::new(sc_storage::Filter::all()))
        .await
        .unwrap();
    rows.sort_by_key(|r: &Nullable| r.n);
    assert_eq!(rows, [row(1, "old"), row(2, "new")]);
}
#[cfg(feature = "sync")]
#[test]
fn blocking_refused_nullable_replacement_keeps_one_row_and_rolls_back_trigger() {
    use sc_storage::sync::{Reader, Writer};
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, path) = fixture();
    db.upsert(&row(1, "old")).unwrap();
    db.upsert(&row(2, "keep")).unwrap();
    let result = db.upsert(&row(1, "refused"));
    assert_refused(&path, result);
    db.upsert(&row(2, "new")).unwrap();
    let mut rows = db
        .select(&sc_storage::Query::new(sc_storage::Filter::all()))
        .unwrap();
    rows.sort_by_key(|r: &Nullable| r.n);
    assert_eq!(rows, [row(1, "old"), row(2, "new")]);
}

fn assert_adapter_owned(error: StorageError) {
    assert_eq!(error.kind(), StorageErrorKind::RolledBack);
    let error = std::error::Error::source(&error)
        .unwrap()
        .downcast_ref::<StorageError>()
        .unwrap();
    assert_eq!(error.kind(), StorageErrorKind::Constraint);
    assert_eq!(error.code(), "DBSQ.SQLITE");
    assert!(!error.retryable());
    assert!(
        std::error::Error::source(error).is_none(),
        "a successful nullable-key lookup did not produce a native SQLite failure"
    );
}
fn native_source(error: &StorageError) -> &rusqlite::Error {
    assert_eq!(error.kind(), StorageErrorKind::RolledBack);
    let error = std::error::Error::source(error)
        .unwrap()
        .downcast_ref::<StorageError>()
        .unwrap();
    std::error::Error::source(error)
        .expect("actual native failure source")
        .downcast_ref::<rusqlite::Error>()
        .expect("original rusqlite error")
}
#[cfg(feature = "async")]
async fn insert(db: &SharedDb, value: Nullable) -> Result<(), StorageError> {
    sc_storage::Transactional::transaction(db, |tx| {
        let value = value.clone();
        Box::pin(async move { sc_storage::Tx::insert(tx, &value).await.map(|_| ()) })
    })
    .await
}
#[cfg(feature = "async")]
#[tokio::test]
async fn nullable_insert_refusal_is_adapter_owned_and_native_failures_retain_sources() {
    use sc_storage::{Reader, Writer};
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, _path) = fixture();
    db.upsert(&row(1, "old")).await.unwrap();
    assert_adapter_owned(insert(&db, row(1, "duplicate")).await.unwrap_err());
    assert_eq!(
        <SharedDb as Reader<Nullable>>::select(
            &db,
            &sc_storage::Query::new(sc_storage::Filter::all())
        )
        .await
        .unwrap(),
        [row(1, "old")]
    );
    let check = insert(&db, row(-1, "native check")).await.unwrap_err();
    assert_eq!(
        native_source(&check).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
    );
    db.apply_schema("DROP TABLE nullable_keys").unwrap();
    let select = insert(&db, row(3, "native select")).await.unwrap_err();
    assert!(native_source(&select).to_string().contains("no such table"));
}
#[cfg(feature = "sync")]
fn blocking_insert(db: &SharedDb, value: &Nullable) -> Result<(), StorageError> {
    sc_storage::sync::Transactional::transaction(db, |tx| {
        sc_storage::sync::Tx::insert(tx, value).map(|_| ())
    })
}
#[cfg(feature = "sync")]
#[test]
fn blocking_nullable_insert_refusal_is_adapter_owned_and_native_failures_retain_sources() {
    use sc_storage::sync::Writer;
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, _path) = fixture();
    db.upsert(&row(1, "old")).unwrap();
    assert_adapter_owned(blocking_insert(&db, &row(1, "duplicate")).unwrap_err());
    assert_eq!(
        <SharedDb as sc_storage::sync::Reader<Nullable>>::select(
            &db,
            &sc_storage::Query::new(sc_storage::Filter::all())
        )
        .unwrap(),
        [row(1, "old")]
    );
    let check = blocking_insert(&db, &row(-1, "native check")).unwrap_err();
    assert_eq!(
        native_source(&check).sqlite_error().unwrap().extended_code,
        rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
    );
    db.apply_schema("DROP TABLE nullable_keys").unwrap();
    let select = blocking_insert(&db, &row(3, "native select")).unwrap_err();
    assert!(native_source(&select).to_string().contains("no such table"));
}
