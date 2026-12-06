#![cfg(test)]
use super::*;
use crate::constants as events;
use sc_command::observability::{RecordingCanonicalLog, SharedCanonicalLog};
use sc_observability_types::{Level, ServiceName};

#[tokio::test]
async fn invalid_in_memory_python_target_emits_and_records_exact_failure() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("resolve").unwrap(),
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let clock = Arc::new(crate::ManualClock::new(
        "2026-10-19T00:00:00Z".parse().unwrap(),
    ));
    let scheduler = crate::Scheduler::new_with_logger(
        store.clone(),
        clock.clone(),
        Arc::new(crate::SeqJitter::default()),
        recorder.clone(),
    );
    let row = scheduler
        .start_async(
            crate::ScheduleSpec::new(
                "resolve",
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let mut invalid = row.clone();
    invalid.spec.hook = crate::HookTarget::Python {
        module: "-not-a-path".into(),
    };
    let coord = Arc::new(RunCoord::with_logger(recorder.clone()));
    let (_sender, shutdown) = tokio::sync::oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: store.clone(),
        clock,
        job: Arc::new(Idle),
        policy: MissedTickPolicy::Coalesce,
        coord,
        reload_poll: std::time::Duration::from_secs(30),
        shutdown,
        #[cfg(feature = "monty")]
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        controller: Arc::new(crate::operation::Controller::new()),
        cooperative: false,
    });
    worker.slots.push(Slot {
        schedule: invalid,
        next: row.next_run_at.map(|at| at.as_datetime()),
        run: None,
        queued: Queued::None,
        last_skipped: None,
    });
    recorder.clear();
    let correlation =
        crate::correlation::run_correlation(&row, row.next_run_at.map(|at| at.as_datetime()));
    worker.launch_selected(0, false, correlation).await;
    let (index, result, guard) =
        tokio::time::timeout(crate::ManualClock::HANG_GUARD, finished(&mut worker.slots))
            .await
            .unwrap();
    worker.on_finished(index, result, guard).await;
    let stored = store.get(row.id).await.unwrap().unwrap();
    assert!(stored.is_active() && stored.enabled);
    let outcome = stored.last_outcome.unwrap();
    assert_eq!(
        outcome.to_string(),
        "failed: TARGET_RESOLVE_FAILED: INVALID_SPEC: invalid schedule: module \"-not-a-path\" is not a path python3 can be given; fix hook target configuration and retry"
    );
    let parts = outcome.failure_parts().unwrap();
    assert_eq!(parts.code, Some("TARGET_RESOLVE_FAILED"));
    assert_eq!(
        parts.recovery,
        Some("fix hook target configuration and retry")
    );
    let events = recorder.events();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.action.as_str() == "target.resolve_failed")
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| event.action.as_str() == "run.finished")
            .count(),
        1
    );
    let origin = events
        .iter()
        .position(|event| event.action.as_str() == "target.resolve_failed")
        .unwrap();
    let terminal = events
        .iter()
        .position(|event| event.action.as_str() == "run.finished")
        .unwrap();
    assert!(origin < terminal);
    assert_eq!(
        events[origin].diagnostic.as_ref().unwrap().code.as_str(),
        "TARGET_RESOLVE_FAILED"
    );
    assert_eq!(
        events[terminal].diagnostic.as_ref().unwrap().code.as_str(),
        "JOB_FAILED"
    );
    assert_eq!(events[origin].target.as_str(), "cron.worker");
    assert_eq!(events[origin].level, Level::Warn);
    assert_eq!(events[origin].outcome.as_ref().unwrap().as_str(), "failed");
    for field in ["schedule", "target", "error"] {
        assert!(events[origin].fields[field].is_string());
    }
    assert_eq!(events[terminal].level, Level::Error);
    assert_eq!(
        events[terminal].outcome.as_ref().unwrap().as_str(),
        "failed"
    );
    assert_eq!(
        events[terminal].fields["error"],
        outcome.to_string().strip_prefix("failed: ").unwrap()
    );
    assert!(events[terminal].fields["schedule"].is_string());
    for event in &events {
        assert_eq!(event.service.as_str(), "resolve");
        assert!(!event.fields.contains_key("code"));
        assert!(event.trace.is_none() && event.state_transition.is_none());
        assert!(
            !event.fields.contains_key("correlation_id") && !event.fields.contains_key("run_id")
        );
        if matches!(
            event.action.as_str(),
            "target.resolve_failed" | "run.launched" | "run.finished"
        ) {
            assert!(event.correlation_id.is_some());
        }
        if let Some(diagnostic) = &event.diagnostic {
            assert_eq!(diagnostic.timestamp, event.timestamp);
        }
        assert!(
            !serde_json::to_string(&event.fields)
                .unwrap()
                .contains("must-not-be-logged")
        );
    }
}

#[test]
fn fixed_origin_rows_use_exact_taxonomy_and_best_effort_envelope() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("worker-test").unwrap(),
    ));
    let logger: SharedCanonicalLog = recorder.clone();
    let rows = [
        (
            events::TARGET_RESOLVE_FAILED,
            "cron.worker",
            "target.resolve_failed",
            Level::Warn,
            Some("failed"),
            Some("TARGET_RESOLVE_FAILED"),
        ),
        (
            events::SCHEDULE_RELOAD_FAILED,
            "cron.worker",
            "schedule.reload_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_RELOAD_FAILED"),
        ),
        (
            events::SCHEDULE_CANCELLED,
            "cron.worker",
            "schedule.cancelled",
            Level::Info,
            Some("stopped"),
            None,
        ),
        (
            events::RUN_TIMED_OUT,
            "cron.worker",
            "run.timed_out",
            Level::Warn,
            Some("timeout"),
            Some("RUN_TIMEOUT"),
        ),
        (
            events::RUN_SKIPPED_IN_FLIGHT,
            "cron.worker",
            "run.skipped_in_flight",
            Level::Info,
            None,
            None,
        ),
        (
            events::RUN_MISSED_SKIPPED,
            "cron.worker",
            "run.missed_skipped",
            Level::Info,
            None,
            None,
        ),
        (
            events::RUN_MISSED_REPLAYED,
            "cron.worker",
            "run.missed_replayed",
            Level::Info,
            None,
            None,
        ),
        (
            events::RUN_LAUNCHED,
            "cron.worker",
            "run.launched",
            Level::Info,
            None,
            None,
        ),
        (
            events::RUN_RECORD_FAILED,
            "cron.worker",
            "run.record_failed",
            Level::Error,
            Some("failed"),
            Some("RUN_RECORD_FAILED"),
        ),
        (
            events::SCHEDULE_NEXT_FAILED,
            "cron.worker",
            "schedule.next_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_NEXT_FAILED"),
        ),
        (
            events::SCHEDULE_STOPPED,
            "cron.worker",
            "schedule.stopped",
            Level::Info,
            Some("stopped"),
            None,
        ),
        (
            events::SCHEDULE_STOP_FAILED,
            "cron.worker",
            "schedule.stop_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_STOP_FAILED"),
        ),
        (
            events::SCHEDULE_DISABLED,
            "cron.worker",
            "schedule.disabled",
            Level::Info,
            Some("stopped"),
            None,
        ),
        (
            events::SCHEDULE_DISABLE_FAILED,
            "cron.worker",
            "schedule.disable_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_DISABLE_FAILED"),
        ),
        (
            events::RUN_FENCED,
            "cron.worker",
            "run.fenced",
            Level::Warn,
            Some("fenced"),
            Some("SCHEDULE_FENCED"),
        ),
        (
            events::DUE_LAUNCHED,
            "cron.scheduler",
            "due.launched",
            Level::Info,
            None,
            None,
        ),
        (
            events::DUE_FENCED,
            "cron.scheduler",
            "due.fenced",
            Level::Warn,
            Some("fenced"),
            Some("SCHEDULE_FENCED"),
        ),
        (
            events::DUE_PARTIAL_WRITE,
            "cron.scheduler",
            "due.partial_write",
            Level::Warn,
            Some("partial"),
            Some("FOLLOW_UP_FENCED"),
        ),
        (
            events::DUE_FOLLOW_UP_FAILED,
            "cron.scheduler",
            "due.follow_up_failed",
            Level::Error,
            Some("partial"),
            Some("FOLLOW_UP_WRITE_FAILED"),
        ),
        (
            events::DUE_RECORD_FAILED,
            "cron.scheduler",
            "due.record_failed",
            Level::Error,
            Some("failed"),
            Some("RUN_RECORD_FAILED"),
        ),
        (
            events::DUE_STOPPED,
            "cron.scheduler",
            "due.stopped",
            Level::Info,
            Some("stopped"),
            None,
        ),
        (
            events::DUE_STOP_FAILED,
            "cron.scheduler",
            "due.stop_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_STOP_FAILED"),
        ),
        (
            events::DUE_NEXT_FAILED,
            "cron.scheduler",
            "due.next_failed",
            Level::Error,
            Some("failed"),
            Some("SCHEDULE_NEXT_FAILED"),
        ),
        (
            events::JOB_JOIN_FAILED,
            "cron.worker",
            "job.join_failed",
            Level::Error,
            Some("failed"),
            Some("JOB_JOIN_FAILED"),
        ),
        #[cfg(feature = "monty")]
        (
            events::DUE_JOIN_FAILED,
            "cron.scheduler",
            "due.join_failed",
            Level::Error,
            Some("failed"),
            Some("DUE_JOIN_FAILED"),
        ),
        (
            events::DUE_TASK_FAILED,
            "cron.scheduler",
            "due.task_failed",
            Level::Error,
            Some("failed"),
            Some("RUN_TASK_FAILED"),
        ),
        #[cfg(feature = "monty")]
        (
            events::MONTY_TICK_FAILED,
            "cron.scheduler",
            "monty.tick_failed",
            Level::Error,
            Some("failed"),
            Some("MONTY_TICK"),
        ),
        #[cfg(feature = "monty")]
        (
            events::FEED_JOIN_FAILED,
            "cron.monty",
            "feed.join_failed",
            Level::Error,
            Some("failed"),
            Some("FEED_JOIN_FAILED"),
        ),
    ];
    for (event, target, action, level, outcome, code) in rows {
        recorder.clear();
        if let Some(event) = event_record(
            logger.service_name().clone(),
            event,
            None,
            serde_json::json!({"error": "opaque"}),
        ) {
            let _ = logger.emit(event);
        };
        let events = recorder.events();
        assert_eq!(events.len(), 1);
        let actual = &events[0];
        assert_eq!(
            (actual.target.as_str(), actual.action.as_str(), actual.level),
            (target, action, level)
        );
        assert_eq!(actual.outcome.as_ref().map(|v| v.as_str()), outcome);
        assert_eq!(actual.diagnostic.as_ref().map(|v| v.code.as_str()), code);
        assert_eq!(actual.service.as_str(), "worker-test");
        assert!(actual.trace.is_none() && actual.state_transition.is_none());
        assert!(!actual.fields.contains_key("code"));
        if let Some(diagnostic) = &actual.diagnostic {
            assert_eq!(diagnostic.timestamp, actual.timestamp);
        }
    }
}

#[tokio::test]
async fn python_resolved_target_carries_the_same_arc_through_run_target() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("python").unwrap(),
    ));
    let logger: SharedCanonicalLog = recorder;
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let clock = Arc::new(crate::SystemClock);
    let scheduler = crate::Scheduler::new_with_logger(
        store,
        clock.clone(),
        Arc::new(crate::SystemJitter),
        logger.clone(),
    );
    let mut spec = crate::ScheduleSpec::new(
        "python",
        "* * * * *",
        std::time::Duration::from_secs(1),
        serde_json::json!({}),
    )
    .unwrap();
    let root = tempfile::tempdir().expect("hook root");
    spec.hook = crate::HookTarget::python(root.path().join("b15-hook.py")).unwrap();
    let row = scheduler.start_async(spec).await.unwrap();
    let job: Arc<dyn crate::Job> = Arc::new(Idle);
    let before = Arc::strong_count(&logger);
    let target = resolve(&job, &row, &logger, None).unwrap();
    assert_eq!(Arc::strong_count(&logger), before + 1);
    let future = run_target(target, clock, &row, std::time::Instant::now());
    assert_eq!(Arc::strong_count(&logger), before + 1);
    drop(future);
    assert_eq!(Arc::strong_count(&logger), before);
}
#[cfg(feature = "monty")]
#[tokio::test]
async fn failed_feed_applies_the_queued_replacement_before_relaunch() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("feed-replace").unwrap(),
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let clock = Arc::new(crate::ManualClock::new(
        "2026-10-19T00:00:00Z".parse().unwrap(),
    ));
    let scheduler = crate::Scheduler::new_with_logger(
        store.clone(),
        clock.clone(),
        Arc::new(crate::SeqJitter::default()),
        recorder.clone(),
    );
    let spec = crate::ScheduleSpec::new(
        "feed-replace",
        "* * * * *",
        std::time::Duration::from_secs(1),
        serde_json::json!({}),
    )
    .unwrap();
    let old = scheduler.start_async(spec.clone()).await.unwrap();
    assert!(
        store
            .stop(
                old.id,
                old.generation,
                crate::Timestamp::from_datetime(clock.now()),
                "replace"
            )
            .await
            .unwrap()
    );
    let replacement = scheduler.start_async(spec).await.unwrap();
    assert_eq!(old.id, replacement.id);
    assert_ne!(old.generation, replacement.generation);
    let coord = Arc::new(RunCoord::with_logger(recorder));
    let (_shutdown_tx, shutdown) = tokio::sync::oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store,
        clock,
        job: Arc::new(Idle),
        policy: MissedTickPolicy::Coalesce,
        coord: coord.clone(),
        reload_poll: std::time::Duration::from_secs(30),
        shutdown,
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        controller: Arc::new(crate::operation::Controller::new()),
        cooperative: false,
    });
    worker.slots.push(Slot {
        schedule: old,
        next: None,
        run: None,
        queued: Queued::Replace(Box::new(replacement.clone())),
        last_skipped: None,
    });
    let guard = MontyFeedGuard::enter(&coord);
    let task: tokio::task::JoinHandle<crate::monty_run::FeedDone> =
        tokio::spawn(async { panic!("controlled feed failure") });
    worker
        .on_finished(0, Finished::Monty(task.await), Some(guard))
        .await;
    assert_eq!(worker.slots.len(), 1);
    assert_eq!(worker.slots[0].schedule.generation, replacement.generation);
    assert!(matches!(worker.slots[0].queued, Queued::None));
    assert_eq!(
        worker.slots[0].next,
        replacement.next_run_at.map(|at| at.as_datetime())
    );
    assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
}

#[cfg(feature = "monty")]
#[tokio::test]
async fn feed_join_panic_emits_origin_then_one_recorded_terminal_and_drops_guard() {
    let recorder = Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("feed").unwrap(),
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let clock = Arc::new(crate::SystemClock);
    let scheduler = crate::Scheduler::new_with_logger(
        store.clone(),
        clock.clone(),
        Arc::new(crate::SystemJitter),
        recorder.clone(),
    );
    let row = scheduler
        .start_async(
            crate::ScheduleSpec::new(
                "feed-panic",
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let coord = Arc::new(RunCoord::with_logger(recorder.clone()));
    let (_shutdown_tx, shutdown) = tokio::sync::oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: store.clone(),
        clock,
        job: Arc::new(Idle),
        policy: MissedTickPolicy::Coalesce,
        coord: coord.clone(),
        reload_poll: std::time::Duration::from_secs(30),
        shutdown,
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        controller: Arc::new(crate::operation::Controller::new()),
        cooperative: false,
    });
    worker.slots.push(Slot {
        schedule: row.clone(),
        next: None,
        run: None,
        queued: Queued::None,
        last_skipped: None,
    });
    let guard = MontyFeedGuard::enter(&coord);
    let task: tokio::task::JoinHandle<crate::monty_run::FeedDone> = tokio::spawn(async {
        panic!("feed panic");
    });
    let result = task.await;
    recorder.clear();
    assert!(
        worker
            .monty_feed_from_join(0, result, Some(guard), None)
            .await
            .is_none()
    );
    assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
    let events = recorder.events();
    assert_eq!(
        events.iter().map(|e| e.action.as_str()).collect::<Vec<_>>(),
        ["feed.join_failed", "run.finished", "schedule.stopped"]
    );
    assert_eq!(
        events[0].diagnostic.as_ref().unwrap().code.as_str(),
        "FEED_JOIN_FAILED"
    );
    assert_eq!(
        events[1].diagnostic.as_ref().unwrap().code.as_str(),
        "JOB_FAILED"
    );
    let saved = store.get(row.id).await.unwrap().unwrap();
    assert!(
        !saved.is_active(),
        "an exhausted failed feed ends its schedule"
    );
    let persisted = saved.last_outcome.unwrap();
    assert_eq!(
        persisted.failure_parts().unwrap().code,
        Some("FEED_JOIN_FAILED")
    );
    assert_eq!(
        persisted.failure_parts().unwrap().message,
        "monty feed task panicked"
    );
    let cancelled_row = scheduler
        .start_async(
            crate::ScheduleSpec::new(
                "feed-cancelled",
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    worker.slots.push(Slot {
        schedule: cancelled_row.clone(),
        next: None,
        run: None,
        queued: Queued::None,
        last_skipped: None,
    });
    let guard = MontyFeedGuard::enter(&coord);
    let cancelled = tokio::spawn(std::future::pending::<crate::monty_run::FeedDone>());
    cancelled.abort();
    assert!(
        worker
            .monty_feed_from_join(0, cancelled.await, Some(guard), None)
            .await
            .is_none()
    );
    assert!(
        !store
            .get(cancelled_row.id)
            .await
            .unwrap()
            .unwrap()
            .is_active()
    );
    assert!(worker.slots.is_empty());
    assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
}
struct Idle;
#[async_trait::async_trait]
impl crate::Job for Idle {
    async fn should_stop(&self, _: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
    async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> RunOutcome {
        RunOutcome::Ok
    }
}

#[tokio::test]
async fn failed_terminal_rows_keep_exact_legacy_detail_bytes_and_fixed_origin() {
    let clock = Arc::new(crate::ManualClock::new(
        chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let scheduler = crate::Scheduler::new(store, clock, Arc::new(crate::SeqJitter::default()));
    let row = scheduler
        .start_async(
            crate::ScheduleSpec::new(
                "bytes",
                "* * * * *",
                std::time::Duration::from_secs(1),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    for (outcome, expected) in [
        (
            RunOutcome::Failed {
                code: None,
                message: "job: boom; detail".into(),
                recovery: None,
            },
            "job: boom; detail",
        ),
        (
            RunOutcome::Failed {
                code: Some("JOB_JOIN_FAILED"),
                message: "boom".into(),
                recovery: Some("fix the job panic and retry"),
            },
            "JOB_JOIN_FAILED: boom; fix the job panic and retry",
        ),
        (
            RunOutcome::Failed {
                code: Some("HOST_REPLY"),
                message: "stop check: reply is not JSON: boom".into(),
                recovery: Some("Fix hook source."),
            },
            "stop check: HOST_REPLY: reply is not JSON: boom; Fix hook source.",
        ),
    ] {
        for event in [events::RUN_FINISHED, events::DUE_FINISHED] {
            let record =
                terminal_event(ServiceName::new("bytes").unwrap(), event, &row, &outcome).unwrap();
            assert_eq!(record.fields["error"], expected);
            assert_eq!(
                record.diagnostic.as_ref().unwrap().code.as_str(),
                "JOB_FAILED"
            );
            assert_eq!(record.outcome.as_ref().unwrap().as_str(), "failed");
        }
    }
}

#[cfg(feature = "monty")]
#[tokio::test]
async fn continuing_monty_feed_cannot_start_tick_after_stop_is_latched() {
    let clock = Arc::new(crate::ManualClock::new(
        "2026-12-05T00:00:00Z".parse().unwrap(),
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let at = crate::Timestamp::from_datetime(clock.now());
    let row = store
        .create(
            &crate::NewSchedule {
                spec: crate::ScheduleSpec::with_hook(
                    "stopped-feed",
                    "* * * * *",
                    std::time::Duration::from_secs(10),
                    serde_json::json!({}),
                    crate::HookTarget::monty("pass").unwrap(),
                )
                .unwrap(),
                jitter: std::time::Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    let coord = Arc::new(RunCoord::new());
    let (_shutdown_tx, shutdown) = tokio::sync::oneshot::channel();
    let controller = Arc::new(crate::operation::Controller::new());
    let mut worker = Worker::new(WorkerParts {
        store,
        clock,
        job: Arc::new(Idle),
        policy: MissedTickPolicy::Coalesce,
        coord: Arc::clone(&coord),
        reload_poll: std::time::Duration::from_secs(30),
        shutdown,
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        controller: Arc::clone(&controller),
        cooperative: true,
    });
    worker.slots.push(Slot {
        schedule: row,
        next: None,
        run: None,
        queued: Queued::None,
        last_skipped: None,
    });
    let guard = MontyFeedGuard::enter(&coord);
    controller.cancel();
    assert!(!worker.stopping, "cached stop flag is intentionally stale");
    worker
        .apply_monty_feed_done(
            0,
            crate::monty_run::FeedDone {
                session: None,
                result: crate::monty_run::FeedResult::Continue,
            },
            Some(guard),
            None,
        )
        .await;
    assert!(
        worker.slots.is_empty(),
        "no tick is admitted after the stop"
    );
    assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
}

#[cfg(feature = "monty")]
#[tokio::test]
async fn final_monty_outcome_ends_exhausted_schedule() {
    let clock = Arc::new(crate::ManualClock::new(
        "2026-12-05T00:00:00Z".parse().unwrap(),
    ));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let at = crate::Timestamp::from_datetime(clock.now());
    let row = store
        .create(
            &crate::NewSchedule {
                spec: crate::ScheduleSpec::with_hook(
                    "final-feed",
                    "* * * * *",
                    std::time::Duration::from_secs(10),
                    serde_json::json!({}),
                    crate::HookTarget::monty("pass").unwrap(),
                )
                .unwrap(),
                jitter: std::time::Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    let coord = Arc::new(RunCoord::new());
    let (_shutdown_tx, shutdown) = tokio::sync::oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: store.clone(),
        clock,
        job: Arc::new(Idle),
        policy: MissedTickPolicy::Coalesce,
        coord: Arc::clone(&coord),
        reload_poll: std::time::Duration::from_secs(30),
        shutdown,
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        controller: Arc::new(crate::operation::Controller::new()),
        cooperative: false,
    });
    worker.slots.push(Slot {
        schedule: row.clone(),
        next: None,
        run: None,
        queued: Queued::None,
        last_skipped: None,
    });
    let guard = MontyFeedGuard::enter(&coord);
    worker
        .apply_monty_feed_done(
            0,
            crate::monty_run::FeedDone {
                session: None,
                result: crate::monty_run::FeedResult::Outcome(RunOutcome::Ok),
            },
            Some(guard),
            None,
        )
        .await;
    assert!(worker.slots.is_empty());
    assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
    let saved = store.get(row.id).await.unwrap().unwrap();
    assert!(!saved.is_active());
    assert_eq!(saved.last_outcome, Some(RunOutcome::Ok));
}
