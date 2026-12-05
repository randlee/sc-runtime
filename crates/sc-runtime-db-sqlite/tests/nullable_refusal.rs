#![cfg(any(feature = "async", feature = "blocking"))]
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
    use sc_storage::Storage;
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, path) = fixture();
    db.write(&row(1, "old")).await.unwrap();
    db.write(&row(2, "keep")).await.unwrap();
    let result = db.write(&row(1, "refused")).await;
    assert_refused(&path, result);
    db.write(&row(2, "new")).await.unwrap();
    let mut rows = db.read_all().await.unwrap();
    rows.sort_by_key(|r: &Nullable| r.n);
    assert_eq!(rows, [row(1, "old"), row(2, "new")]);
}
#[cfg(feature = "blocking")]
#[test]
fn blocking_refused_nullable_replacement_keeps_one_row_and_rolls_back_trigger() {
    use sc_storage::blocking::BlockingStorage;
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db, path) = fixture();
    db.write(&row(1, "old")).unwrap();
    db.write(&row(2, "keep")).unwrap();
    let result = db.write(&row(1, "refused"));
    assert_refused(&path, result);
    db.write(&row(2, "new")).unwrap();
    let mut rows = db.read_all().unwrap();
    rows.sort_by_key(|r: &Nullable| r.n);
    assert_eq!(rows, [row(1, "old"), row(2, "new")]);
}
