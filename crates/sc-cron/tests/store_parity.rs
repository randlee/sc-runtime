//! The scenario table is the shared behavior contract for each CronStore.
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use sc_cron::{
    AsyncStore, CronError, CronRow, CronStorage, Generation, ManualClock, NewSchedule, RunOutcome,
    ScheduleLimits, ScheduleQuery, ScheduleSelection, ScheduleSpec, Scheduler, SeqJitter,
    Timestamp,
};
#[cfg(feature = "blocking")]
use sc_cron::{ScheduleStore, SqliteScheduleStore};
use sc_storage::conformance::MemoryStorage;
use sc_storage::{AtomicStorage, StorageError, StorageErrorKind, TransactionMode, TransactionSpec};

fn at() -> Timestamp {
    "2026-10-19T00:00:00Z".parse().expect("timestamp")
}

fn new_schedule(name: &str) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(10),
            serde_json::json!({"name": name}),
        )
        .expect("spec"),
        jitter: Duration::ZERO,
        next_run_at: at(),
    }
}

async fn assert_self_flag_is_rejected<S: AsyncStore + 'static>(
    scheduler: &Scheduler<S, ManualClock, SeqJitter>,
) -> sc_cron::Schedule {
    let spec = new_schedule("self-flag").spec;
    let before = scheduler.start_async(spec.clone()).await.unwrap();
    let result = scheduler
        .replace_and_set_enabled_async(spec.clone(), false, vec![(spec.name.clone(), true)])
        .await;
    assert!(matches!(result, Err(CronError::InvalidSpec(_))));
    before
}

#[tokio::test]
async fn memory_storage_runs_the_cron_store_scenario_table() {
    let memory = MemoryStorage::new();
    let store = Arc::new(CronStorage::new(memory.clone(), ScheduleLimits::default()));
    let scenarios = [
        "create and reject duplicate active name",
        "query bounded pages in ascending id order by selection",
        "toggle enabled state without ending the schedule",
        "replace an active row and advance its generation",
        "reject self-flag replacement without changing either store",
        "fence stale generations",
    ];
    let mut first = None;
    let mut second = None;

    for scenario in scenarios {
        match scenario {
            "create and reject duplicate active name" => {
                let created = store.create(&new_schedule("first"), at()).await.unwrap();
                assert_eq!(created.id.get(), 1);
                assert!(
                    matches!(
                        store.create(&new_schedule("first"), at()).await,
                        Err(sc_cron::CronError::AlreadyActive(_))
                    ),
                    "an active name is unique"
                );
                first = Some(created);
                second = Some(store.create(&new_schedule("second"), at()).await.unwrap());
            }
            "query bounded pages in ascending id order by selection" => {
                let ended = second.as_ref().expect("second row");
                assert!(
                    store
                        .stop(ended.id, ended.generation, at(), "done")
                        .await
                        .unwrap()
                );
                let active = store
                    .query(&ScheduleQuery {
                        selection: ScheduleSelection::Active,
                        name: None,
                        after_id: None,
                        limit: 1,
                    })
                    .await
                    .unwrap();
                assert_eq!(active.items.len(), 1);
                assert_eq!(active.items[0].id, first.as_ref().unwrap().id);
                let ended_page = store
                    .query(&ScheduleQuery {
                        selection: ScheduleSelection::Ended,
                        name: None,
                        after_id: None,
                        limit: 1,
                    })
                    .await
                    .unwrap();
                assert_eq!(ended_page.items.len(), 1);
                assert_eq!(ended_page.items[0].id, ended.id);
            }
            "fence stale generations" => {
                let row = first.as_ref().expect("first row");
                assert!(
                    !store
                        .record_run(row.id, Generation::new(1).unwrap(), at(), &RunOutcome::Ok,)
                        .await
                        .unwrap()
                );
            }
            "toggle enabled state without ending the schedule" => {
                let row = first.as_ref().expect("first row");
                assert!(store.set_enabled(&row.spec.name, false).await.unwrap());
                let stored = store.get(row.id).await.unwrap().unwrap();
                assert!(!stored.enabled);
                assert!(stored.is_active());
            }
            "replace an active row and advance its generation" => {
                let before = first.as_ref().expect("first row");
                let replacement = store
                    .replace_and_set_enabled(&new_schedule("first"), true, at(), &[])
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(replacement.id, before.id);
                assert_eq!(replacement.generation.get(), before.generation.get() + 1);
                first = Some(replacement);
            }
            "reject self-flag replacement without changing either store" => {
                let scheduler = Scheduler::new(
                    Arc::clone(&store),
                    Arc::new(ManualClock::new(at().as_datetime())),
                    Arc::new(SeqJitter::default()),
                );
                let before = assert_self_flag_is_rejected(&scheduler).await;
                let after = store.get(before.id).await.unwrap().unwrap();
                assert_eq!(after, before);
                assert_eq!(after.generation, before.generation);

                #[cfg(feature = "blocking")]
                {
                    let legacy = Arc::new(
                        SqliteScheduleStore::open_in_memory(ScheduleLimits::default()).unwrap(),
                    );
                    let legacy_scheduler = Scheduler::new(
                        Arc::clone(&legacy),
                        Arc::new(ManualClock::new(at().as_datetime())),
                        Arc::new(SeqJitter::default()),
                    );
                    let legacy_before = assert_self_flag_is_rejected(&legacy_scheduler).await;
                    let legacy_after = legacy.get(legacy_before.id).unwrap().unwrap();
                    assert_eq!(legacy_after, legacy_before);
                    assert_eq!(legacy_after.generation, legacy_before.generation);
                }
            }
            _ => unreachable!("scenario table entry"),
        }
    }

    let capped = CronStorage::new(
        MemoryStorage::new(),
        ScheduleLimits {
            max_schedule_rows: NonZeroUsize::new(1),
        },
    );
    capped.create(&new_schedule("one"), at()).await.unwrap();
    let error = capped
        .create(&new_schedule("two"), at())
        .await
        .expect_err("active row cap");
    assert!(matches!(error, sc_cron::CronError::InvalidSpec(_)));

    // A producer failure rolls back its transaction; CronStorage reads the same
    // MemoryStorage instance after the failed producer.
    let rolled_back = CronRow {
        id: 99,
        generation: 1,
        name: "rollback".into(),
        expr: "* * * * *".into(),
        timeout_ms: 10_000,
        jitter_ms: 0,
        payload: "{}".into(),
        created_at: at().to_string(),
        next_run_at: Some(at().to_string()),
        last_run_at: None,
        last_outcome: None,
        ended_at: None,
        stop_reason: None,
        enabled: 1,
        hook_kind: "rust".into(),
        hook_module: "".into(),
        hook_source: "".into(),
        hook_environment: r#"{"dotenv":[],"variables":{}}"#.into(),
    };
    let failure = memory
        .transaction(
            &TransactionSpec::new("parity producer failure", TransactionMode::ReadWrite),
            |tx| {
                let row = rolled_back.clone();
                Box::pin(async move {
                    tx.insert(&row).await?;
                    Err::<(), _>(StorageError::new(
                        StorageErrorKind::Other,
                        "TEST.PRODUCER_REFUSED",
                        "producer refused",
                        false,
                        "Do not replay.",
                    ))
                })
            },
        )
        .await
        .expect_err("producer failure");
    assert_eq!(failure.kind(), StorageErrorKind::Other);
    assert!(
        store
            .get(sc_cron::ScheduleId::new(99))
            .await
            .unwrap()
            .is_none()
    );

    // The typed row decoder refuses an oversized persisted environment document.
    let oversized = CronRow {
        id: 100,
        hook_environment: " ".repeat(256 * 1024 + 1),
        name: "oversized".into(),
        ..rolled_back
    };
    memory
        .transaction(
            &TransactionSpec::new("insert oversized row", TransactionMode::ReadWrite),
            |tx| {
                let row = oversized.clone();
                Box::pin(async move { tx.insert(&row).await })
            },
        )
        .await
        .unwrap();
    let error = store
        .get(sc_cron::ScheduleId::new(100))
        .await
        .expect_err("decode limit");
    assert!(
        matches!(error, sc_cron::CronError::Store(ref e) if e.kind() == sc_cron::StoreErrorKind::Corrupt)
    );
}
