//! The application uses one real SQLite database.
#![cfg(feature = "general-db")]
#[path = "support/sqlite.rs"]
mod sqlite;

use sc_runtime_db_sqlite::SharedDb;
use sc_storage::{
    Reader, StorageError, StorageErrorKind, StorageRow, StorageValue, Transactional, Tx, Writer,
};

#[derive(Debug, PartialEq)]
struct Widget {
    id: String,
    name: String,
}
impl StorageRow for Widget {
    const TABLE: &'static str = "widgets";
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Text(self.id.clone()),
            StorageValue::Text(self.name.clone()),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Text(id), StorageValue::Text(name)] => Ok(Self {
                id: id.clone(),
                name: name.clone(),
            }),
            _ => Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.ROW",
                "bad widget row",
                false,
                "inspect widget",
            )),
        }
    }
}
#[tokio::test]
async fn application_database_preserves_rows_and_rolls_back_failed_transactions() {
    let root = tempfile::tempdir().expect("root");
    let path = root.path().join("application.db");
    let db = sqlite::open(&path);
    service::apply_sqlite_schema(&db).expect("application schema");
    service::apply_sqlite_schema(&db).expect("idempotent schema");
    let widget = Widget {
        id: "widget-1".into(),
        name: "one".into(),
    };
    <SharedDb as Writer<Widget>>::insert(&db, &widget)
        .await
        .expect("widget write");
    let key = [StorageValue::Text(widget.id.clone())];
    assert_eq!(
        <SharedDb as Reader<Widget>>::get(&db, &key).await.unwrap(),
        Some(widget)
    );
    let error = db
        .transaction(|tx| {
            Box::pin(async move {
                tx.upsert(&Widget {
                    id: "doomed".into(),
                    name: "rollback".into(),
                })
                .await?;
                Err::<(), _>(StorageError::new(
                    StorageErrorKind::Other,
                    "TEST.ROLLBACK",
                    "producer refused",
                    false,
                    "retry",
                ))
            })
        })
        .await
        .expect_err("producer failure");
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.code(), "TEST.ROLLBACK");
    assert!(
        <SharedDb as Reader<Widget>>::get(&db, &[StorageValue::Text("doomed".into())])
            .await
            .unwrap()
            .is_none()
    );
    drop(db);
    let reopened = sqlite::open(&path);
    service::apply_sqlite_schema(&reopened).expect("second start schema");
    assert!(
        <SharedDb as Reader<Widget>>::get(&reopened, &key)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        <SharedDb as Writer<Widget>>::delete(&reopened, &key)
            .await
            .unwrap()
    );
    assert!(
        <SharedDb as Reader<Widget>>::get(&reopened, &key)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!root.path().join("cron.db").exists());
}
