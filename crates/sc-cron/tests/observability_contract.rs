#![cfg(all(feature = "async", feature = "blocking"))]

mod common;

use std::sync::Arc;
use std::time::Duration;

use sc_command::observability::{RecordingCanonicalLog, RejectingCanonicalLog, SharedCanonicalLog};
use sc_cron::{
    CronStorage, PythonHook, ScheduleLimits, ScheduleSpec, Scheduler, SeqJitter, SystemClock,
    SystemJitter,
};
use sc_observability_types::ServiceName;

#[test]
fn generic_providers_and_shared_coord_keep_original_identity() {
    let store = Arc::new(common::RecordingStore::new());
    let jitter = Arc::new(SeqJitter::new([Duration::from_millis(123)]));
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("injected").unwrap(),
    ));
    let logger: SharedCanonicalLog = recorder.clone();
    let scheduler_store = store.scheduler_store();
    let scheduler = Scheduler::new_with_logger(
        Arc::clone(&scheduler_store),
        Arc::new(SystemClock),
        Arc::clone(&jitter),
        Arc::clone(&logger),
    );
    assert!(Arc::ptr_eq(scheduler.store(), &scheduler_store));
    let shared = scheduler.share();
    assert!(Arc::ptr_eq(shared.store(), &scheduler_store));
    assert_eq!(Arc::strong_count(&logger), 3); // caller, recorder, one shared RunCoord
    let row = shared
        .start(
            ScheduleSpec::new(
                "sentinel",
                "* * * * *",
                Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(row.jitter, Duration::from_millis(123));
    assert_eq!(jitter.calls().len(), 1);
    let events = recorder.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].target.as_str(), "cron.scheduler");
    assert_eq!(events[0].action.as_str(), "logger.attached");
    assert_eq!(events[0].service.as_str(), "injected");
}

#[test]
fn supplied_store_and_jitter_share_the_handle_and_defaults_stay_fixed() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("builtins").unwrap(),
    ));
    let logger: SharedCanonicalLog = recorder.clone();
    let scheduler = Scheduler::new_with_logger(
        Arc::new(CronStorage::new(
            sc_storage::conformance::MemoryStorage::new(),
            ScheduleLimits::default(),
        )),
        Arc::new(SystemClock),
        Arc::new(SystemJitter::with_logger(Arc::clone(&logger))),
        Arc::clone(&logger),
    );
    // recorder + caller + store + jitter + RunCoord all share the same allocation.
    assert_eq!(Arc::strong_count(&logger), 5);
    assert_eq!(recorder.events().len(), 1);
    assert!(format!("{:?}", scheduler.store()).contains("builtins"));
    drop(scheduler);
    assert_eq!(Arc::strong_count(&logger), 2);
    let store = CronStorage::new(
        sc_storage::conformance::MemoryStorage::new(),
        ScheduleLimits::default(),
    );
    assert!(format!("{store:?}").contains("sc-cron"));
    assert!(format!("{SystemJitter:?}").contains("sc-cron"));
    let legacy = Scheduler::new(
        Arc::new(store),
        Arc::new(SystemClock),
        Arc::new(SystemJitter),
    );
    assert!(format!("{legacy:?}").contains("sc-cron"));
}

#[test]
fn rejection_is_best_effort_for_scheduler_and_python_constructor() {
    let reject = Arc::new(RejectingCanonicalLog::new(
        ServiceName::new("reject").unwrap(),
    ));
    let scheduler = Scheduler::new_with_logger(
        common::RecordingStore::new().scheduler_store(),
        Arc::new(SystemClock),
        Arc::new(SystemJitter),
        reject.clone(),
    );
    assert_eq!(reject.attempts(), 1);
    let row = scheduler
        .start(
            ScheduleSpec::new(
                "still-works",
                "* * * * *",
                Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(row.spec.name.as_str(), "still-works");
    let hook = PythonHook::new_with_logger("hooks/test.py", reject).unwrap();
    assert_eq!(hook, PythonHook::new("hooks/test.py").unwrap());
}

#[tokio::test]
async fn worker_retains_shared_logger_without_reattachment() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("worker-identity").unwrap(),
    ));
    let logger: SharedCanonicalLog = recorder.clone();
    let scheduler = Scheduler::new_with_logger(
        common::RecordingStore::new().scheduler_store(),
        Arc::new(SystemClock),
        Arc::new(SeqJitter::new([])),
        Arc::clone(&logger),
    );
    let shared = scheduler.share();
    let worker = shared.spawn_worker(Arc::new(common::ScriptedJob::new()));
    assert!(format!("{worker:?}").contains("worker-identity"));
    assert_eq!(Arc::strong_count(&logger), 4); // caller, recorder, RunCoord, WorkerHandle
    drop(scheduler);
    drop(shared);
    assert_eq!(recorder.events().len(), 1);
    assert!(
        worker
            .shutdown(tokio::time::Instant::now() + Duration::from_secs(2))
            .await
    );
    assert_eq!(Arc::strong_count(&logger), 2);
}

#[test]
fn manifest_and_owned_sources_do_not_construct_full_runtime() {
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("sc-observability-types.workspace = true"));
    // Resolved normal package identities are enforced for both libraries by
    // the shared observability-dependencies check in the existing CI test path.
    for source in [
        include_str!("../src/coord.rs"),
        include_str!("../src/scheduler.rs"),
        include_str!("../src/hook.rs"),
        include_str!("../src/process.rs"),
    ] {
        assert!(!source.contains("enqueue_blocking"));
        assert!(!source.contains(".log("));
        assert!(!source.contains("LoggerBuilder"));
    }
}

#[tokio::test]
async fn run_due_and_worker_emit_identical_event_sequences() {
    use sc_cron::{Clock, ManualClock, RunOutcome};

    async fn sequence(worker: bool) -> Vec<sc_observability_types::LogEvent> {
        let store = Arc::new(common::RecordingStore::new());
        let clock = Arc::new(ManualClock::new(common::at("2026-10-19T00:00:00Z")));
        let recorder = Arc::new(RecordingCanonicalLog::new(
            ServiceName::new("completion-parity").unwrap(),
        ));
        let scheduler = Scheduler::new_with_logger(
            store.scheduler_store(),
            clock.clone(),
            Arc::new(SeqJitter::default()),
            recorder.clone(),
        );
        let row = scheduler
            .start(
                ScheduleSpec::new(
                    "same-row",
                    "0 * * * * *",
                    Duration::from_secs(20),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .unwrap();
        if worker {
            let parks = clock.parks();
            let handle = scheduler.spawn_worker(common::idle_job());
            clock.wait_parks_above(parks).await;
            clock.advance(chrono::Duration::seconds(60));
            store.wait_recorded(&row, RunOutcome::Ok).await;
            // Joining is the causal witness that recording and emission both finished.
            common::shutdown(handle).await;
        } else {
            clock.advance(chrono::Duration::seconds(60));
            let runs = scheduler.run_due(common::idle_job()).await.unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].outcome, RunOutcome::Ok);
        }
        assert_eq!(clock.now(), common::at("2026-10-19T00:01:00Z"));
        let events: Vec<_> = recorder
            .events()
            .into_iter()
            .filter(|event| {
                matches!(
                    event.action.as_str(),
                    "run.launched" | "run.finished" | "due.launched" | "due.finished"
                )
            })
            .collect();
        let expected = if worker {
            [
                ("cron.worker", "run.launched"),
                ("cron.worker", "run.finished"),
            ]
        } else {
            [
                ("cron.scheduler", "due.launched"),
                ("cron.scheduler", "due.finished"),
            ]
        };
        assert_eq!(
            events
                .iter()
                .map(|event| (event.target.as_str(), event.action.as_str()))
                .collect::<Vec<_>>(),
            expected
        );
        events
    }

    let worker = sequence(true).await;
    let due = sequence(false).await;
    for (worker, due) in worker.iter().zip(&due) {
        assert_eq!(worker.level, due.level);
        assert_eq!(worker.service, due.service);
        assert_eq!(worker.outcome, due.outcome);
        assert_eq!(worker.fields, due.fields);
        assert_eq!(worker.correlation_id, due.correlation_id);
        assert_eq!(worker.diagnostic, due.diagnostic);
    }
}
