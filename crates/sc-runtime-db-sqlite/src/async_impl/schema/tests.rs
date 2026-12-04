#![cfg(test)]
use super::*;
use crate::constants::FAILURE_GUARD;
use sc_storage::{StorageErrorKind, StorageRow, StorageValue};

#[derive(Debug)]
struct Entry<const KIND: u8 = 0>(i64, String);
impl<const KIND: u8> StorageRow for Entry<KIND> {
    const TABLE: &'static str = if KIND == 1 { "migrated" } else { "entries" };
    const COLUMNS: &'static [&'static str] = &["id", "payload"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(self.0),
            StorageValue::Text(self.1.clone()),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Integer(id), StorageValue::Text(text)] => Ok(Self(*id, text.clone())),
            _ => panic!("unexpected entry shape"),
        }
    }
}
fn initial() -> SchemaSpec {
    SchemaSpec::new("migration", "one").add_create_statement(
        StorageEngine::Sqlite,
        "CREATE TABLE entries (id INTEGER PRIMARY KEY, payload TEXT)",
    )
}
fn upgrade(fail: bool) -> UpgradeStep {
    UpgradeStep::new("one", "two")
        .add_statement(
            StorageEngine::Sqlite,
            "CREATE TABLE migrated (id INTEGER PRIMARY KEY, payload TEXT)",
        )
        .with_data_step(move |tx| {
            Box::pin(async move {
                let document: serde_json::Value = serde_json::from_str(
                    r#"[{"id":7,"payload":"from document"},{"id":9,"payload":"second row"}]"#,
                )
                .unwrap();
                for row in document.as_array().unwrap() {
                    tx.insert(&Entry::<1>(
                        row["id"].as_i64().unwrap(),
                        row["payload"].as_str().unwrap().into(),
                    ))
                    .await?;
                    if fail {
                        return Err(crate::schema::mismatch("deliberate data-step failure"));
                    }
                }
                Ok(())
            })
        })
}
#[tokio::test]
async fn data_step_commits_with_version_and_rolls_back_rows_and_ddl_on_error() {
    tokio::time::timeout(FAILURE_GUARD, async {
        for fail in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("data.db");
            let db = SqliteDatabase::open(&path, crate::SqliteOpenOptions::default())
                .await
                .unwrap();
            sc_storage::register_schema(&db, &initial()).await.unwrap();
            let spec = SchemaSpec::new("migration", "two").add_upgrade_step(upgrade(fail));
            let result = sc_storage::register_schema(&db, &spec).await;
            assert_eq!(result.is_err(), fail);
            if !fail {
                assert!(
                    !db.run_upgrade_step("migration", &spec.upgrade_steps()[0])
                        .await
                        .unwrap()
                );
            }
            assert_eq!(
                sc_storage::schema_version(&db, "migration")
                    .await
                    .unwrap()
                    .as_deref(),
                Some(if fail { "one" } else { "two" })
            );
            let rows = <SqliteDatabase as sc_storage::Storage<Entry>>::read_all(&db)
                .await
                .unwrap();
            assert!(rows.is_empty());
            if !fail {
                let mut migrated = <SqliteDatabase as sc_storage::Storage<Entry<1>>>::read_all(&db)
                    .await
                    .unwrap();
                migrated.sort_by_key(|row| row.0);
                assert_eq!(
                    migrated
                        .iter()
                        .map(|row| (row.0, row.1.as_str()))
                        .collect::<Vec<_>>(),
                    [(7, "from document"), (9, "second row")]
                );
            }
            let observer = rusqlite::Connection::open(&path).unwrap();
            let exists: bool = observer
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name='migrated')",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(exists, !fail);
        }
    })
    .await
    .expect("data migration hang guard");
}
#[tokio::test]
async fn controlled_deadline_cancels_data_step_and_rolls_back_before_next_request() {
    tokio::time::timeout(FAILURE_GUARD, async {
        let directory = tempfile::tempdir().unwrap();
        let db = SqliteDatabase::open(directory.path().join("expiry.db"), crate::SqliteOpenOptions::default()).await.unwrap();
        sc_storage::register_schema(&db, &initial()).await.unwrap();
        let (entered, entry) = oneshot::channel();
        let signal = std::sync::Mutex::new(Some(entered));
        let step = UpgradeStep::new("one", "two")
            .add_statement(StorageEngine::Sqlite, "INSERT INTO entries VALUES (1, 'statement')")
            .with_data_step(move |tx| {
                let entered = signal.lock().unwrap().take().unwrap();
                Box::pin(async move {
                    tx.insert(&Entry::<0>(2, "producer".into())).await?;
                    let _ = entered.send(());
                    std::future::pending::<Result<(), StorageError>>().await
                })
            });
        let (expire, expiry) = oneshot::channel();
        let call = db.schema_data_with_expiry(Change::Upgrade("migration".into(), step.clone()), &step, || async { expiry.await.unwrap(); });
        let call = std::pin::pin!(call);
        let mut call = call;
        tokio::select! { biased; r = &mut call => panic!("finished before expiry: {r:?}"), _ = entry => {} }
        expire.send(()).unwrap();
        let error = call.await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        assert!(!error.retryable());
        assert_eq!(sc_storage::schema_version(&db, "migration").await.unwrap().as_deref(), Some("one"));
        assert!(<SqliteDatabase as sc_storage::Storage<Entry>>::read_all(&db).await.unwrap().is_empty());
    }).await.expect("controlled schema deadline hang guard");
}

#[tokio::test]
async fn held_external_writer_with_zero_lock_wait_returns_timeout_and_recovers() {
    tokio::time::timeout(FAILURE_GUARD, async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locked.db");
        let options = crate::SqliteOpenOptions {
            busy_timeout: std::time::Duration::ZERO,
            ..Default::default()
        };
        let db = SqliteDatabase::open(&path, options).await.unwrap();
        let external = rusqlite::Connection::open(&path).unwrap();
        external.execute_batch("BEGIN IMMEDIATE").unwrap();
        let error = sc_storage::register_schema(&db, &initial())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Timeout);
        external.execute_batch("ROLLBACK").unwrap();
        sc_storage::register_schema(&db, &initial()).await.unwrap();
        assert_eq!(
            sc_storage::schema_version(&db, "migration")
                .await
                .unwrap()
                .as_deref(),
            Some("one")
        );
    })
    .await
    .expect("native lock wait hang guard");
}
