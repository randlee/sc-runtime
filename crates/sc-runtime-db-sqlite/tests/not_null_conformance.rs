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
async fn not_null_violation_is_constraint() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-null.sqlite3");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TABLE conformance_items (id INTEGER PRIMARY KEY, label TEXT NOT NULL, score INTEGER NOT NULL, ratio REAL NOT NULL)").unwrap();
    drop(connection);
    let db = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    sc_storage::conformance::not_null_violation_is_constraint(&db)
        .await
        .unwrap();
}
