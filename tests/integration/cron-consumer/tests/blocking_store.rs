//! Plain synchronous application use of the new SQLite-backed port.
use sc_cron::{
    BlockingCronStorage, CronRow, Generation, NewSchedule, RunOutcome, SQLITE_SCHEMA,
    ScheduleLimits, ScheduleQuery, ScheduleSpec, ScheduleStore, Timestamp,
};
use sc_runtime_db_sqlite::{SharedDb, SqliteObservability, SqliteObservabilityEvent};
use sc_storage::{
    StorageError, StorageErrorKind, StorageValue, TransactionMode, TransactionSpec,
    blocking::BlockingAtomicStorage,
};
use std::{num::NonZeroUsize, sync::Arc, time::Duration};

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
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .unwrap(),
        jitter: Duration::ZERO,
        next_run_at: at,
    }
}

#[test]
fn synchronous_adapter_enforces_limits_fences_pages_and_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(SQLITE_SCHEMA)
        .unwrap();
    let db = SharedDb::new(&path, Arc::new(Observer), Default::default()).unwrap();
    let store = BlockingCronStorage::new(
        db.clone(),
        ScheduleLimits {
            max_schedule_rows: NonZeroUsize::new(2),
        },
    );
    let at: Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
    let first = store.create(&schedule("first", at), at).unwrap();
    let second = store.create(&schedule("second", at), at).unwrap();
    assert!(store.create(&schedule("over-capacity", at), at).is_err());
    let page = store
        .query(&ScheduleQuery {
            limit: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, first.id);
    assert_eq!(page.next_after_id, Some(first.id));
    assert!(
        !store
            .record_run(
                first.id,
                Generation::new(first.generation.get() + 1).unwrap(),
                at,
                at,
                &RunOutcome::Ok
            )
            .unwrap()
    );
    let key = [StorageValue::Integer(second.id.get() as i64)];
    let result: Result<(), StorageError> = db.transaction(
        TransactionSpec::new("rollback proof", TransactionMode::ReadWrite),
        |tx| {
            let mut row: CronRow = tx.read(&key)?.unwrap();
            row.enabled = 0;
            tx.write(&row)?;
            Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.ROLLBACK",
                "producer refused",
                false,
                "retry",
            ))
        },
    );
    assert!(result.is_err());
    assert!(store.get(second.id).unwrap().unwrap().enabled);
}
