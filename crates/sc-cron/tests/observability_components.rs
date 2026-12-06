#![cfg(all(feature = "async", feature = "blocking"))]

use std::sync::Arc;
use std::time::Duration;

use sc_command::observability::{RejectingCanonicalLog, SharedCanonicalLog};
use sc_cron::{
    CronRow, CronStorage, ScheduleLimits, ScheduleSpec, Scheduler, SeqJitter, SystemClock,
};
use sc_observability_types::{Level, ServiceName};
use sc_storage::Storage;

#[path = "../src/test_observability.rs"]
mod test_observability;
use test_observability::{recorder, row};

async fn corrupt_row(log: SharedCanonicalLog) {
    let memory = sc_storage::conformance::MemoryStorage::new();
    let store = Arc::new(CronStorage::new(memory.clone(), ScheduleLimits::default()));
    let scheduler = Scheduler::new_with_logger(
        store.clone(),
        Arc::new(SystemClock),
        Arc::new(SeqJitter::new([])),
        log,
    );
    let mut bad = None;
    for name in ["bad", "good"] {
        let row = scheduler
            .start_async(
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
        if name == "bad" {
            bad = Some(row.id);
        }
    }
    let key = [sc_storage::StorageValue::Integer(bad.unwrap().get() as i64)];
    let mut row: CronRow = memory.read(&key).await.unwrap().unwrap();
    row.payload = "not json".into();
    memory.write(&row).await.unwrap();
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
