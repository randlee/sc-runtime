#![cfg(all(feature = "async", feature = "blocking"))]

use std::sync::Arc;
use std::time::Duration;

use sc_command::observability::{RejectingCanonicalLog, SharedCanonicalLog};
use sc_cron::{
    ScheduleLimits, ScheduleSpec, ScheduleStore, Scheduler, SeqJitter, SqliteScheduleStore,
    SystemClock,
};
use sc_observability_types::{Level, ServiceName};

#[path = "../src/test_observability.rs"]
mod test_observability;
use test_observability::{recorder, row};

fn corrupt_row(log: SharedCanonicalLog) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("cron.db");
    let store = Arc::new(
        SqliteScheduleStore::open_with_logger(&path, ScheduleLimits::default(), log.clone())
            .unwrap(),
    );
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
        let listed = store.list_active().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].spec.name.as_str(), "good");
    }
}

#[test]
fn corrupt_rows_emit_one_canonical_row_and_rejection_does_not_change_skipping() {
    let log = recorder();
    corrupt_row(log.clone());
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
    corrupt_row(reject.clone());
    assert_eq!(reject.attempts(), 2); // one attachment plus one corrupt row
}
