//! Persistence of schedule identity across deletion and database reopen.
use sc_cron::{
    CronRow, CronStorage, NewSchedule, SQLITE_SCHEMA, ScheduleLimits, ScheduleSpec, ScheduleStore,
    SqliteScheduleStore, Timestamp,
};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageError, StorageQuery, StorageValue};
use std::{sync::Arc, time::Duration};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}

fn schedule(name: &str, at: Timestamp) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(10),
            serde_json::json!({}),
        )
        .unwrap(),
        jitter: Duration::ZERO,
        next_run_at: at,
    }
}

#[tokio::test]
async fn deleted_highest_id_is_not_reused_after_sqlite_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("cron.db");
    let at: Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
    let legacy = SqliteScheduleStore::open(&path, ScheduleLimits::default()).unwrap();
    let first = legacy.create(&schedule("first", at), at).unwrap();
    drop(legacy);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SQLITE_SCHEMA)
        .unwrap();
    let open =
        || SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    let db = open();
    let store = CronStorage::new(db.clone(), ScheduleLimits::default());
    let highest = store.create(&schedule("highest", at), at).await.unwrap();
    assert!(
        <SharedDb as StorageQuery<CronRow>>::delete(
            &db,
            &[StorageValue::Integer(highest.id.get() as i64)]
        )
        .await
        .unwrap()
    );
    drop(store);
    drop(db);
    let reopened = CronStorage::new(open(), ScheduleLimits::default());
    let next = reopened.create(&schedule("next", at), at).await.unwrap();
    assert!(next.id > highest.id && highest.id > first.id);
}
