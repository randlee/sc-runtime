//! The application uses one real SQLite database.
#![cfg(feature = "general-db")]

use sc_runtime_db_sqlite::SharedDb;
use sc_storage::{
    Reader, StorageRow, StorageValue, Transactional, Tx, Writer, compat::StorageError,
    compat::StorageErrorKind,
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
            _ => Err(sc_storage::compat::new(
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
    let first_open = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("application schema");
    drop(first_open);
    let db = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("idempotent migration")
        .database();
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
                Err::<(), _>(sc_storage::compat::new(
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
    use sc_storage::compat::AdapterError as _;
    assert_eq!(error.kind(), StorageErrorKind::Other);
    assert_eq!(error.adapter_code(), "TEST.ROLLBACK");
    assert!(
        <SharedDb as Reader<Widget>>::get(&db, &[StorageValue::Text("doomed".into())])
            .await
            .unwrap()
            .is_none()
    );
    drop(db);
    let reopened = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(path))
        .await
        .expect("second start schema")
        .database();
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
