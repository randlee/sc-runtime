//! The application and cron use one real SQLite database.
#![cfg(feature = "cron")]
#[path = "support/sqlite.rs"]
mod sqlite;

use std::{num::NonZeroUsize, sync::Arc, time::Duration};
use sc_cron::{CronError, CronRow, CronStorage, Generation, NewSchedule, ScheduleLimits, ScheduleQuery, ScheduleSelection, ScheduleSpec, Timestamp};
use sc_runtime_db_sqlite::SharedDb;
use sc_storage::{AtomicStorage, Storage, StorageError, StorageErrorKind, StorageQuery, StorageRow, StorageValue, TransactionMode, TransactionSpec};

#[derive(Debug, PartialEq)]
struct Widget { id: String, name: String }
impl StorageRow for Widget {
    const TABLE: &'static str = "widgets";
    const COLUMNS: &'static [&'static str] = &["id", "name"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![StorageValue::Text(self.id.clone()), StorageValue::Text(self.name.clone())])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Text(id), StorageValue::Text(name)] => Ok(Self { id: id.clone(), name: name.clone() }),
            _ => Err(StorageError::new(StorageErrorKind::Other, "TEST.ROW", "bad widget row", false, "inspect widget")),
        }
    }
}
fn schedule(name: &str, at: Timestamp) -> NewSchedule {
    NewSchedule { spec: ScheduleSpec::new(name, "* * * * *", Duration::from_secs(10), serde_json::json!({})).expect("spec"), jitter: Duration::ZERO, next_run_at: at }
}

#[tokio::test]
async fn application_and_cron_share_schema_and_atomic_storage_across_starts() {
    let root = tempfile::tempdir().expect("root");
    let path = root.path().join("application.db");
    let db = sqlite::open(&path);
    service::apply_sqlite_schema(&db, &[sc_cron::SQLITE_SCHEMA]).expect("application schema");
    service::apply_sqlite_schema(&db, &[sc_cron::SQLITE_SCHEMA]).expect("idempotent schema");
    let widget = Widget { id: "widget-1".into(), name: "one".into() };
    <SharedDb as Storage<Widget>>::write(&db, &widget).await.expect("widget write");
    let key = [StorageValue::Text(widget.id.clone())];
    assert_eq!(<SharedDb as Storage<Widget>>::read(&db, &key).await.unwrap(), Some(widget));
    assert!(<SharedDb as StorageQuery<Widget>>::delete(&db, &key).await.unwrap());
    assert_eq!(<SharedDb as Storage<Widget>>::read(&db, &key).await.unwrap(), None);

    let limits = ScheduleLimits::with_max_schedule_rows(NonZeroUsize::new(2));
    let cron = Arc::new(CronStorage::new(db.clone(), limits));
    let clock = Arc::new(sc_cron::SystemClock);
    let jitter = Arc::new(sc_cron::SystemJitter::default());
    let scheduler = sc_cron::Scheduler::new(Arc::clone(&cron), clock, jitter);
    let first = scheduler.start_async(schedule("first", "2026-10-19T00:00:00Z".parse().unwrap()).spec).await.unwrap();
    scheduler.start_async(schedule("second", "2026-10-19T00:00:00Z".parse().unwrap()).spec).await.unwrap();
    assert!(matches!(scheduler.start_async(schedule("third", "2026-10-19T00:00:00Z".parse().unwrap()).spec).await, Err(CronError::InvalidSpec(_))));
    let page = cron.query(&ScheduleQuery { selection: ScheduleSelection::Active, name: None, after_id: None, limit: 1 }).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.next_after_id.is_some());
    let stale = Generation::new(first.generation.get() + 1).unwrap();
    assert!(
        !cron
            .stop(
                first.id,
                stale,
                "2026-10-19T00:00:00Z".parse().unwrap(),
                "stale"
            )
            .await
            .unwrap()
    );
    let row = <SharedDb as Storage<CronRow>>::read(&db, &[StorageValue::Integer(first.id.get() as i64)]).await.unwrap().unwrap();
    let mut doomed = row.clone();
    doomed.id = 999;
    doomed.name = "rolled-back".into();
    let spec = TransactionSpec::new("rollback-proof", TransactionMode::ReadWrite);
    let error = db.transaction(&spec, |tx| {
        let doomed = doomed.clone();
        Box::pin(async move {
            tx.write(&doomed).await?;
            Err::<(), _>(StorageError::new(StorageErrorKind::Other, "TEST.ROLLBACK", "producer refused", false, "retry"))
        })
    }).await.expect_err("producer failure");
    assert_eq!(error.code(), "TEST.ROLLBACK");
    assert!(<SharedDb as Storage<CronRow>>::read(&db, &[StorageValue::Integer(999)]).await.unwrap().is_none());
    drop(scheduler);
    drop(cron);
    drop(db);
    let reopened = sqlite::open(&path);
    service::apply_sqlite_schema(&reopened, &[sc_cron::SQLITE_SCHEMA]).expect("second start schema");
    let cron = CronStorage::new(reopened, limits);
    assert!(cron.get(first.id).await.unwrap().is_some());
    assert!(!root.path().join("cron.db").exists());
}
