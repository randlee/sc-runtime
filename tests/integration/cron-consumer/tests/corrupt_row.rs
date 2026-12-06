//! The application-owned SQLite adapter reports corrupt cron rows.
use sc_cron::{
    CronError, CronStorage, NewSchedule, SQLITE_SCHEMA, ScheduleLimits, ScheduleSpec,
    StoreErrorKind, Timestamp,
};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::StorageError;
use std::{sync::Arc, time::Duration};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}

#[tokio::test]
async fn corrupt_sqlite_row_is_reported_and_skipped_without_hiding_good_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SQLITE_SCHEMA)
        .unwrap();
    let schema = rusqlite::Connection::open(&path).unwrap();
    let default: String = schema.query_row(
        "SELECT dflt_value FROM pragma_table_info('sc_cron_schedule') WHERE name='hook_environment'",
        [], |row| row.get(0),
    ).unwrap();
    assert_eq!(default, "'{\"dotenv\":[],\"variables\":{}}'");
    drop(schema);
    let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    let store = CronStorage::new(db, ScheduleLimits::default());
    let at: Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
    for name in ["bad", "good"] {
        store
            .create(
                &NewSchedule {
                    spec: ScheduleSpec::new(
                        name,
                        "* * * * *",
                        Duration::from_secs(1),
                        serde_json::json!({}),
                    )
                    .unwrap(),
                    jitter: Duration::ZERO,
                    next_run_at: at,
                },
                at,
            )
            .await
            .unwrap();
    }
    let rows = store.list_active().await.unwrap();
    let bad = rows
        .iter()
        .find(|row| row.spec.name.as_str() == "bad")
        .unwrap()
        .id;
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE sc_cron_schedule SET payload = 'not json' WHERE name = 'bad'",
            [],
        )
        .unwrap();
    assert!(
        matches!(store.get(bad).await, Err(CronError::Store(error)) if error.kind() == StoreErrorKind::Corrupt)
    );
    let rows = store.list_active().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].spec.name.as_str(), "good");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("PRAGMA ignore_check_constraints=ON; UPDATE sc_cron_schedule SET payload='{}', timeout_ms='bad' WHERE name='bad'").unwrap();
    let rows = store.list_active().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].spec.name.as_str(), "good");
}

#[tokio::test]
async fn stored_python_paths_obey_the_same_validation_as_new_targets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute_batch(SQLITE_SCHEMA).unwrap();
    let db = SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    let store = CronStorage::new(db, ScheduleLimits::default());
    let at: Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
    let row = store
        .create(
            &NewSchedule {
                spec: ScheduleSpec::new(
                    "python",
                    "* * * * *",
                    Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
                jitter: Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    for module in ["-bad.py", "invalid\0module.py"] {
        assert!(sc_cron::HookTarget::python(module).is_err());
        sql.execute("UPDATE sc_cron_schedule SET hook_kind='python', hook_module=?1, hook_source='' WHERE name='python'", [module]).unwrap();
        assert!(
            matches!(store.get(row.id).await, Err(CronError::Store(error)) if error.kind() == StoreErrorKind::Corrupt)
        );
        assert!(store.list_active().await.unwrap().is_empty());
    }
}
