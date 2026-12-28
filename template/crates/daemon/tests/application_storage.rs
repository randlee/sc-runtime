//! The application uses one real SQLite database.
#![cfg(feature = "general-db")]

use sc_runtime_db_sqlite::SharedDb;
use sc_storage::{Reader, StorageRow, StorageValue, Transactional, Tx, Writer};

mod producer {
    sc_error::error_codes! {
        classes { INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary." }
        TEST_ROLLBACK wire "TEST.ROLLBACK" => INTERNAL, Error, "producer refused", "";
    }
}

#[derive(Debug, PartialEq)]
struct Widget {
    id: String,
    name: String,
}
impl StorageRow for Widget {
    const TABLE: &'static str = "widgets";
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, sc_error::Error> {
        Ok(vec![
            StorageValue::Text(self.id.clone()),
            StorageValue::Text(self.name.clone()),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, sc_error::Error> {
        match values.as_slice() {
            [StorageValue::Text(id), StorageValue::Text(name)] => Ok(Self {
                id: id.clone(),
                name: name.clone(),
            }),
            _ => Err(sc_storage::codes::other("bad widget row")),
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
                Err::<(), _>(producer::test_rollback())
            })
        })
        .await
        .expect_err("producer failure");
    assert!(sc_storage::StorageError::of(&error).is_none());
    assert_eq!(error.code(), producer::TEST_ROLLBACK);
    assert_eq!(error.message(), "producer refused");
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
