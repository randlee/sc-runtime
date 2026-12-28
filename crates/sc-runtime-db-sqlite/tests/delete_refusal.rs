#![cfg(any(feature = "async", feature = "sync"))]
use sc_error::Error as StorageError;
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageValue, conformance::Item};
use std::{path::Path, sync::Arc};
struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
fn fixture() -> (tempfile::TempDir, SharedDb, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refused-delete.sqlite");
    rusqlite::Connection::open(&path).unwrap().execute_batch(
        "CREATE TABLE conformance_items(id INTEGER PRIMARY KEY, label TEXT NOT NULL, score INTEGER, ratio REAL NOT NULL); \
         CREATE TABLE audit(id INTEGER); \
         CREATE TRIGGER refuse BEFORE DELETE ON conformance_items WHEN old.id=1 BEGIN \
         INSERT INTO audit VALUES(old.id); SELECT RAISE(IGNORE); END;"
    ).unwrap();
    let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    (dir, db, path)
}
fn item(id: i64) -> Item {
    Item {
        id,
        label: "retained".into(),
        score: None,
        ratio: 1.5,
    }
}
fn assert_refusal(path: &Path, result: Result<bool, StorageError>) {
    let connection = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM conformance_items WHERE id=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM audit", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0,
        "a refused delete must roll back earlier trigger writes"
    );
    let error = result.unwrap_err();
    assert_eq!(error.code(), sc_storage::codes::CONSTRAINT);
    assert!(
        error
            .fields()
            .details
            .contains(&("adapter_code", "DBSQ.SQLITE".into()))
    );
    assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
}
#[cfg(feature = "async")]
#[tokio::test]
async fn async_refused_delete_preserves_the_row_and_rolls_back_trigger_effects() {
    use sc_storage::{Reader, Writer};
    hexide_testing::await_guarded(
        async {
            let (_dir, db, path) = fixture();
            for id in [1, 2] {
                db.upsert(&item(id)).await.unwrap();
            }
            let result = <SharedDb as Writer<Item>>::delete(&db, &[StorageValue::Integer(1)]).await;
            assert_refusal(&path, result);
            assert_eq!(
                <SharedDb as Reader<Item>>::get(&db, &[StorageValue::Integer(1)])
                    .await
                    .unwrap(),
                Some(item(1))
            );
            assert!(
                <SharedDb as Writer<Item>>::delete(&db, &[StorageValue::Integer(2)])
                    .await
                    .unwrap()
            );
            assert!(
                !<SharedDb as Writer<Item>>::delete(&db, &[StorageValue::Integer(2)])
                    .await
                    .unwrap()
            );
        },
        &"async refused-delete fixture",
    )
    .await;
}
#[cfg(feature = "sync")]
fn blocking_case() {
    use sc_storage::sync::Writer;
    let (_dir, db, path) = fixture();
    for id in [1, 2] {
        db.upsert(&item(id)).unwrap();
    }
    let result =
        <SharedDb as sc_storage::sync::Writer<Item>>::delete(&db, &[StorageValue::Integer(1)]);
    assert_refusal(&path, result);
    assert_eq!(
        <SharedDb as sc_storage::sync::Reader<Item>>::get(&db, &[StorageValue::Integer(1)])
            .unwrap(),
        Some(item(1))
    );
    assert!(
        <SharedDb as sc_storage::sync::Writer<Item>>::delete(&db, &[StorageValue::Integer(2)])
            .unwrap()
    );
    assert!(
        !<SharedDb as sc_storage::sync::Writer<Item>>::delete(&db, &[StorageValue::Integer(2)])
            .unwrap()
    );
}
#[cfg(feature = "sync")]
#[test]
fn blocking_refused_delete_preserves_the_row_and_rolls_back_trigger_effects() {
    let (done, completion) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        let _ = done.send(std::panic::catch_unwind(blocking_case));
    });
    let result = hexide_testing::recv_guarded(&completion, &"blocking refused-delete fixture");
    worker.join().unwrap();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
