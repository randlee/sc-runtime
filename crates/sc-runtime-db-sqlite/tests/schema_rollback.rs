#![cfg(any(feature = "async", feature = "blocking"))]
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageError, StorageValue, conformance::Item};
use std::sync::Arc;

const FAILED_SCHEMA: &str = "BEGIN; CREATE TABLE partial_schema(id INTEGER); CREATE INDEX bad_index ON nonexistent_schema(id); COMMIT;";
const UNCLOSED_SCHEMA: &str = "BEGIN; CREATE TABLE partial_schema(id INTEGER);";
const VALID_SCHEMA: &str = "BEGIN; CREATE TABLE conformance_items(id INTEGER PRIMARY KEY, label TEXT NOT NULL, score INTEGER, ratio REAL NOT NULL); COMMIT;";
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
fn recovered(sql: &str, native_failure: bool) -> (tempfile::TempDir, SharedDb) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema.sqlite");
    let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    let error = db
        .apply_schema(sql)
        .expect_err("failed or unclosed schema must be refused");
    assert_eq!(error.code(), "DBSQ.SQLITE");
    assert_eq!(error.kind(), sc_storage::StorageErrorKind::Other);
    assert!(!error.retryable());
    if native_failure {
        let source = std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<rusqlite::Error>()
            .unwrap();
        assert_eq!(
            source.sqlite_error().unwrap().extended_code,
            rusqlite::ffi::SQLITE_ERROR
        );
        assert!(source.to_string().contains("nonexistent_schema"));
    }
    let reader = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        reader
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='partial_schema'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    db.apply_schema(VALID_SCHEMA)
        .expect("a later migration must start and commit on the same connection");
    assert_eq!(
        reader
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name='conformance_items'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    (directory, db)
}
fn item() -> Item {
    Item {
        id: 1,
        label: "after migration".into(),
        score: None,
        ratio: 1.5,
    }
}
#[cfg(feature = "async")]
async fn async_case(sql: &str, native_failure: bool) {
    use sc_storage::Storage;
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db) = recovered(sql, native_failure);
    db.write(&item()).await.unwrap();
    assert_eq!(
        db.read(&[StorageValue::Integer(1)]).await.unwrap(),
        Some(item())
    );
}
#[cfg(feature = "async")]
#[tokio::test]
async fn failed_schema_rolls_back_and_async_writer_recovers() {
    async_case(FAILED_SCHEMA, true).await;
}
#[cfg(feature = "async")]
#[tokio::test]
async fn unclosed_schema_is_refused_and_async_writer_recovers() {
    async_case(UNCLOSED_SCHEMA, false).await;
}
#[cfg(feature = "blocking")]
fn blocking_case(sql: &str, native_failure: bool) {
    use sc_storage::blocking::BlockingStorage;
    let _guard = hexide_testing::HangGuard::new();
    let (_directory, db) = recovered(sql, native_failure);
    db.write(&item()).unwrap();
    assert_eq!(db.read(&[StorageValue::Integer(1)]).unwrap(), Some(item()));
}
#[cfg(feature = "blocking")]
#[test]
fn failed_schema_rolls_back_and_blocking_writer_recovers() {
    blocking_case(FAILED_SCHEMA, true);
}
#[cfg(feature = "blocking")]
#[test]
fn unclosed_schema_is_refused_and_blocking_writer_recovers() {
    blocking_case(UNCLOSED_SCHEMA, false);
}
