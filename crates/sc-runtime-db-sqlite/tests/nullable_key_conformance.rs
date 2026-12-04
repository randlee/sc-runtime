#![cfg(feature = "async")]
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use std::sync::Arc;
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
#[tokio::test]
async fn writing_a_null_key_twice_replaces_the_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE nullable_write_probe (id INTEGER UNIQUE, payload TEXT NOT NULL)",
        )
        .unwrap();
    drop(connection);
    let db = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    sc_storage::conformance::nullable_key_write_replaces(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn null_key_insert_refuses_existing_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable-insert.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE nullable_write_probe (id INTEGER UNIQUE, payload TEXT NOT NULL)",
        )
        .unwrap();
    drop(connection);
    let db = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    sc_storage::conformance::nullable_key_insert_refuses_duplicate(&db)
        .await
        .unwrap();
}
