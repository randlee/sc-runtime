//! Embedder schedule row limit (ADR-RUN-0014).
//!
//! The clock is manual. Nothing waits on a timer.

#![expect(
    clippy::expect_used,
    reason = "test code: a failed expectation is the test failure"
)]

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use sc_cron::{
    CronError, CronStorage, ManualClock, ScheduleLimits, ScheduleSpec, Scheduler, SeqJitter,
};

fn limits(rows: usize) -> ScheduleLimits {
    ScheduleLimits {
        max_schedule_rows: NonZeroUsize::new(rows),
    }
}

async fn open(path: &std::path::Path, rows: ScheduleLimits) -> Scheduler<ManualClock, SeqJitter> {
    let db = sc_runtime_db_sqlite::async_impl::SqliteDatabase::open(
        path,
        sc_runtime_db_sqlite::SqliteOpenOptions::default(),
    )
    .await
    .expect("open database");
    sc_storage::register_schema(&db, &sc_cron::schema_spec())
        .await
        .expect("register schema");
    Scheduler::new(
        Arc::new(CronStorage::new(db, rows)),
        Arc::new(ManualClock::new(
            "2026-10-19T00:00:00Z".parse().expect("timestamp"),
        )),
        Arc::new(SeqJitter::default()),
    )
}

fn spec(name: &str) -> ScheduleSpec {
    ScheduleSpec::new(
        name,
        "0 * * * * *",
        Duration::from_secs(20),
        serde_json::json!({}),
    )
    .expect("spec")
}

fn invalid_spec(error: CronError) -> String {
    match error {
        CronError::InvalidSpec(detail) => detail,
        other => panic!("expected InvalidSpec, got {other}"),
    }
}

#[tokio::test]
async fn at_the_limit_a_new_name_is_invalid_and_replace_is_not() {
    let root = tempfile::tempdir().expect("tempdir");
    let path = root.path().join("cron.db");
    let scheduler = open(&path, limits(1)).await;
    assert_eq!(scheduler.limits(), limits(1));
    assert_eq!(scheduler.store().limits(), limits(1));

    let first = scheduler.start(spec("alpha")).await.expect("first");
    scheduler
        .set_enabled(&first.spec.name, false)
        .await
        .expect("disable");
    let error = scheduler.start(spec("beta")).await.expect_err("over limit");
    assert_eq!(
        error.recovery(),
        "correct the named field; if the detail names the schedule row limit, stop or delete a schedule to free a row, or raise ScheduleLimits at store open or in app config"
    );
    let detail = invalid_spec(error);
    assert_eq!(
        scheduler.store().list_active().await.expect("list").len(),
        1
    );
    assert!(detail.contains("schedule row limit is 1"), "{detail}");
    assert!(detail.contains("current row count is 1"), "{detail}");
    assert_eq!(
        scheduler
            .start(spec("beta"))
            .await
            .expect_err("still over")
            .code(),
        "INVALID_SPEC"
    );

    let replaced = scheduler
        .replace_and_set_enabled(spec("alpha"), true, &[])
        .await
        .expect("replace");
    assert_eq!(replaced.spec.name.as_str(), "alpha");
    assert_eq!(
        scheduler.store().list_active().await.expect("list").len(),
        1
    );
    let still = invalid_spec(
        scheduler
            .start(spec("beta"))
            .await
            .expect_err("replace kept the count"),
    );
    assert!(still.contains("current row count is 1"), "{still}");
}

#[tokio::test]
async fn delete_frees_a_slot_for_a_new_name() {
    let root = tempfile::tempdir().expect("tempdir");
    let scheduler = open(&root.path().join("cron.db"), limits(1)).await;
    let first = scheduler.start(spec("alpha")).await.expect("first");
    scheduler
        .stop(first.id, first.generation, "deleted")
        .await
        .expect("delete");
    assert!(
        scheduler
            .store()
            .list_active()
            .await
            .expect("list")
            .is_empty()
    );
    scheduler.start(spec("beta")).await.expect("slot freed");
    assert_eq!(
        scheduler.store().list_active().await.expect("list").len(),
        1
    );
}

#[tokio::test]
async fn restarting_an_ended_name_claims_a_slot() {
    let root = tempfile::tempdir().expect("tempdir");
    let path = root.path().join("cron.db");
    let scheduler = open(&path, limits(1)).await;
    let first = scheduler.start(spec("alpha")).await.expect("first");
    scheduler
        .stop(first.id, first.generation, "deleted")
        .await
        .expect("delete");
    scheduler.start(spec("beta")).await.expect("other name");
    let detail = invalid_spec(
        scheduler
            .replace_and_set_enabled(spec("alpha"), true, &[])
            .await
            .expect_err("ended name at the limit"),
    );
    assert!(detail.contains("current row count is 1"), "{detail}");
    assert_eq!(
        scheduler.store().list_active().await.expect("list").len(),
        1
    );
}

#[tokio::test]
async fn unlimited_accepts_more_rows_than_the_template_default() {
    let root = tempfile::tempdir().expect("tempdir");
    let scheduler = open(&root.path().join("cron.db"), ScheduleLimits::default()).await;
    assert!(scheduler.limits().max_schedule_rows.is_none());
    for index in 0..12 {
        scheduler
            .start(spec(&format!("n{index}")))
            .await
            .expect("unlimited");
    }
    assert_eq!(
        scheduler.store().list_active().await.expect("list").len(),
        12
    );

    let capped = open(&root.path().join("capped.db"), limits(10)).await;
    for index in 0..10 {
        capped
            .start(spec(&format!("c{index}")))
            .await
            .expect("under ten");
    }
    let detail = invalid_spec(capped.start(spec("overflow")).await.expect_err("eleventh"));
    assert!(detail.contains("schedule row limit is 10"), "{detail}");
    assert!(detail.contains("current row count is 10"), "{detail}");
}

#[tokio::test]
async fn lowering_the_limit_keeps_existing_rows() {
    let root = tempfile::tempdir().expect("tempdir");
    let path = root.path().join("cron.db");
    {
        let scheduler = open(&path, ScheduleLimits::default()).await;
        scheduler.start(spec("alpha")).await.expect("alpha");
        scheduler.start(spec("beta")).await.expect("beta");
        scheduler.start(spec("gamma")).await.expect("gamma");
    }
    let scheduler = open(&path, limits(1)).await;
    assert_eq!(
        scheduler.store().list_active().await.expect("kept").len(),
        3
    );
    let detail = invalid_spec(scheduler.start(spec("delta")).await.expect_err("new name"));
    assert!(detail.contains("schedule row limit is 1"), "{detail}");
    assert!(detail.contains("current row count is 3"), "{detail}");
    scheduler
        .replace_and_set_enabled(spec("alpha"), false, &[])
        .await
        .expect("replace existing");
    assert_eq!(
        scheduler
            .store()
            .list_active()
            .await
            .expect("still kept")
            .len(),
        3
    );
}
