use std::sync::Arc;
use std::time::Duration;

use sc_command::observability::{RejectingCanonicalLog, SharedCanonicalLog};
use sc_cron::{CronStorage, ScheduleLimits, ScheduleSpec, Scheduler, SeqJitter, SystemClock};
use sc_observability_types::{Level, ServiceName};

#[path = "../../../../crates/sc-cron/src/test_observability.rs"]
mod test_observability;
use test_observability::{recorder, row};

struct Observer;
impl sc_runtime_db_sqlite::SqliteObservability for Observer {
    fn emit(
        &self,
        _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
    ) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
async fn corrupt_row(log: SharedCanonicalLog) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("cron.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(connection);
    let adapter = sc_runtime_db_sqlite::SharedDb::new(
        &path,
        Arc::new(Observer),
        sc_runtime_db_sqlite::SharedReadPoolConfig::default(),
    )
    .unwrap();
    let store = Arc::new(CronStorage::new(adapter, ScheduleLimits::default()));
    let scheduler = Scheduler::new_with_logger(
        store.clone(),
        Arc::new(SystemClock),
        Arc::new(SeqJitter::new([])),
        log,
    );
    for name in ["bad", "good"] {
        scheduler
            .start(
                ScheduleSpec::new(
                    name,
                    "* * * * *",
                    Duration::from_secs(1),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
    }
    rusqlite::Connection::open(path)
        .unwrap()
        .execute(
            "UPDATE sc_cron_schedule SET payload = 'not json' WHERE name = 'bad'",
            [],
        )
        .unwrap();
    for _ in 0..2 {
        let listed = store.list_active().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].spec.name.as_str(), "good");
    }
}

#[tokio::test]
async fn corrupt_rows_emit_one_canonical_row_and_rejection_does_not_change_skipping() {
    let log = recorder();
    corrupt_row(log.clone()).await;
    let events: Vec<_> = log
        .events()
        .into_iter()
        .filter(|event| event.action.as_str() == "row.corrupt")
        .collect();
    assert_eq!(events.len(), 1);
    row(
        &events[0],
        "cron.store",
        "row.corrupt",
        Level::Warn,
        "failed",
        "CORRUPT_SCHEDULE_ROW",
    );
    assert_eq!(events[0].fields["schedule_name"], "bad");
    assert!(events[0].fields["schedule_id"].is_u64());
    assert!(events[0].fields["error"].is_string());
    let reject = Arc::new(RejectingCanonicalLog::new(
        ServiceName::new("reject").unwrap(),
    ));
    corrupt_row(reject.clone()).await;
    assert_eq!(reject.attempts(), 2); // one attachment plus one corrupt row
}
