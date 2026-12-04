#![cfg(unix)]
#[path = "../../../../crates/sc-cron/tests/common/mod.rs"]
mod common;
use common::{Stub, at};
use sc_cron::{RunOutcome, ScheduleStore};
use std::time::Duration;

#[tokio::test]
async fn a_python_row_in_the_first_release_schema_runs_with_empty_environment() {
    let stub = Stub::new();
    stub.reply("stop", r#"{"action": "continue", "reason": "ok"}"#);
    let root = tempfile::tempdir().expect("tempdir");
    let path = root.path().join("cron.db");
    let store = std::sync::Arc::new(
        cron_consumer_proof::SynchronousStore::open(&path).expect("first-release store"),
    );
    let clock = std::sync::Arc::new(sc_cron::ManualClock::new(at("2026-10-19T00:00:00Z")));
    let scheduler = sc_cron::Scheduler::new(
        store.clone(),
        clock.clone(),
        std::sync::Arc::new(sc_cron::SeqJitter::default()),
    );
    let spec = sc_cron::ScheduleSpec::with_hook(
        "stored-python",
        "0 * * * * *",
        Duration::from_secs(20),
        serde_json::json!({}),
        sc_cron::HookTarget::python(stub.module()).expect("target"),
    )
    .expect("spec");
    let row = scheduler.start(spec).await.expect("start");
    assert!(row.spec.environment.is_empty());
    clock.advance(chrono::Duration::seconds(60));
    let runs = scheduler.run_due(common::idle_job()).await.expect("due");
    assert_eq!(runs[0].outcome, RunOutcome::Ok);
    assert_eq!(
        store.get(row.id).expect("get").expect("row").last_outcome,
        Some(RunOutcome::Ok)
    );
    assert_eq!(stub.calls().len(), 2, "stop and tick both ran");
}
