#![cfg(test)]
use super::*;

#[test]
fn reload_retry_doubles_per_failure_then_caps_at_one_minute() {
    let now = DateTime::<Utc>::UNIX_EPOCH;
    let mut retry = ReloadRetry::default();
    let mut delays = Vec::new();
    for _ in 0..9 {
        retry.failed(now);
        delays.push(retry.due.map(|due| (due - now).num_seconds()));
    }
    let expected = [1, 2, 4, 8, 16, 32, 60, 60, 60].map(Some);
    assert_eq!(delays, expected);
    assert!(!retry.is_due(now));
    assert!(retry.is_due(now + chrono::Duration::seconds(60)));
}

#[test]
fn reload_retry_delay_never_overflows() {
    for failures in (62..=64).chain([u32::MAX - 1, u32::MAX]) {
        assert_eq!(
            ReloadRetry::delay(failures),
            chrono::Duration::seconds(60),
            "{failures}"
        );
    }
    let now = DateTime::<Utc>::UNIX_EPOCH;
    let mut retry = ReloadRetry {
        failures: u32::MAX,
        due: None,
    };
    retry.failed(now);
    assert_eq!(retry.failures, u32::MAX);
    assert_eq!(retry.due, Some(now + chrono::Duration::seconds(60)));
}

#[test]
fn reload_retry_success_clears_the_backoff() {
    let now = DateTime::<Utc>::UNIX_EPOCH;
    let mut retry = ReloadRetry::default();
    retry.failed(now);
    retry.failed(now);
    retry.succeeded();
    assert!(retry.due.is_none());
    assert!(!retry.is_due(now + chrono::Duration::days(1)));
    retry.failed(now);
    assert_eq!(retry.due, Some(now + chrono::Duration::seconds(1)));
}

struct ExpiryJob;
#[async_trait::async_trait]
impl Job for ExpiryJob {
    async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
        RunOutcome::Ok
    }
    async fn should_stop(&self, _: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
}

struct AdvanceOnDrop(Arc<crate::ManualClock>);
impl Drop for AdvanceOnDrop {
    fn drop(&mut self) {
        self.0.advance(chrono::Duration::seconds(10));
    }
}

#[tokio::test]
async fn expiry_rechecks_time_after_joining_each_run() {
    let clock = Arc::new(crate::ManualClock::new(DateTime::<Utc>::UNIX_EPOCH));
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    let scheduler = crate::Scheduler::new(
        Arc::clone(&store),
        Arc::clone(&clock),
        Arc::new(crate::SystemJitter),
    );
    let job: Arc<dyn Job> = Arc::new(ExpiryJob);
    let (_shutdown_tx, shutdown) = oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: store.clone(),
        clock: Arc::clone(&clock),
        job,
        policy: MissedTickPolicy::Coalesce,
        coord: Arc::new(RunCoord::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        #[cfg(feature = "monty")]
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        controller: Arc::new(crate::operation::Controller::new()),
        cooperative: false,
        shutdown,
        reload_poll: Duration::from_secs(30),
    });
    let now = clock.monotonic_now();
    let advance = AdvanceOnDrop(Arc::clone(&clock));
    let first = tokio::spawn(async move {
        let _advance = advance;
        std::future::pending::<Report>().await
    });
    let second = tokio::spawn(std::future::pending::<Report>());
    for (index, handle) in [first, second].into_iter().enumerate() {
        let row = scheduler
            .start_async(
                crate::ScheduleSpec::new(
                    &format!("expiry-{index}"),
                    "* * * * *",
                    Duration::from_secs(5),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        worker.slots.push(Slot {
            next: row.next_run_at.map(|at| at.as_datetime()),
            schedule: row,
            run: Some(InFlight {
                correlation: None,
                handle: Some(RunHandle::Abortable(handle)),
                deadline: now + Duration::from_secs(index as u64 * 5),
                guard: None,
            }),
            queued: Queued::None,
            last_skipped: None,
        });
    }
    // Joining the first aborted future advances time past the second deadline.
    // Both tasks stay pending until explicitly aborted; no scheduling race is required.
    worker
        .abort_abortable(Some(worker.clock.monotonic_now()))
        .await;
    assert!(worker.slots.iter().all(|slot| slot.run.is_none()));
    for slot in &worker.slots {
        assert_eq!(
            store
                .get(slot.schedule.id)
                .await
                .unwrap()
                .unwrap()
                .last_outcome,
            Some(RunOutcome::TimedOut)
        );
    }
}

struct OverflowClock {
    monotonic: Instant,
    wall: DateTime<Utc>,
}
#[async_trait::async_trait]
impl Clock for OverflowClock {
    fn now(&self) -> DateTime<Utc> {
        self.wall
    }
    fn monotonic_now(&self) -> Instant {
        self.monotonic
    }
    async fn sleep_until(&self, _: DateTime<Utc>) {
        std::future::pending::<()>().await
    }
}
fn overflow_clock() -> Arc<OverflowClock> {
    let base = Instant::now();
    let (mut low, mut high) = (0_u64, u64::MAX);
    while low < high {
        let middle = low + (high - low) / 2 + 1;
        if base
            .checked_add(std::time::Duration::from_secs(middle))
            .is_some()
        {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let monotonic = base
        .checked_add(std::time::Duration::from_secs(low))
        .unwrap();
    assert!(
        monotonic
            .checked_add(std::time::Duration::from_secs(10))
            .is_none()
    );
    Arc::new(OverflowClock {
        monotonic,
        wall: "2026-12-05T00:00:00Z".parse().unwrap(),
    })
}

#[tokio::test]
async fn overflowing_deadline_records_hook_failure_for_worker_and_due_run() {
    let clock = overflow_clock();
    let at = Timestamp::from_datetime(clock.wall);
    let store = Arc::new(crate::CronStorage::new(
        crate::test_adapter::TestAdapter::default(),
        crate::ScheduleLimits::default(),
    ));
    for (name, hook) in [
        ("rust-overflow", HookTarget::Rust),
        ("monty-overflow", HookTarget::monty("pass").unwrap()),
    ] {
        let row = store
            .create(
                &crate::NewSchedule {
                    spec: crate::ScheduleSpec::with_hook(
                        name,
                        "* * * * *",
                        std::time::Duration::from_secs(10),
                        serde_json::json!({}),
                        hook,
                    )
                    .unwrap(),
                    jitter: std::time::Duration::ZERO,
                    next_run_at: at,
                },
                at,
            )
            .await
            .unwrap();
        let (_shutdown, receiver) = oneshot::channel();
        let mut worker = Worker::new(WorkerParts {
            store: store.clone(),
            clock: Arc::clone(&clock),
            job: Arc::new(ExpiryJob),
            policy: MissedTickPolicy::Coalesce,
            coord: Arc::new(RunCoord::new()),
            environment: Arc::new(crate::HookEnvironmentHost::new()),
            #[cfg(feature = "monty")]
            hosts: Arc::new(crate::MontyHostRegistry::new()),
            controller: Arc::new(crate::operation::Controller::new()),
            cooperative: false,
            shutdown: receiver,
            reload_poll: std::time::Duration::from_secs(30),
        });
        worker.slots.push(Slot {
            schedule: row.clone(),
            next: Some(clock.wall),
            run: None,
            queued: Queued::None,
            last_skipped: None,
        });
        worker.launch(0, None).await;
        let saved = store.get(row.id).await.unwrap().unwrap();
        let outcome = saved.last_outcome.unwrap().to_string();
        assert!(
            outcome.contains("HOOK_FAILED") && outcome.contains("deadline overflows the clock"),
            "{outcome}"
        );
        assert!(worker.slots[0].run.is_none());
        store
            .stop(row.id, row.generation, at, "test complete")
            .await
            .unwrap();
    }
    let row = store
        .create(
            &crate::NewSchedule {
                spec: crate::ScheduleSpec::new(
                    "due-overflow",
                    "* * * * *",
                    std::time::Duration::from_secs(10),
                    serde_json::json!({}),
                )
                .unwrap(),
                jitter: std::time::Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    let scheduler =
        crate::Scheduler::new(store.clone(), clock, Arc::new(crate::SeqJitter::default()));
    let due = scheduler.run_due(Arc::new(ExpiryJob)).await.unwrap();
    assert_eq!(due.len(), 1);
    assert!(
        due[0]
            .outcome
            .to_string()
            .contains("deadline overflows the clock")
    );
    assert!(
        store
            .get(row.id)
            .await
            .unwrap()
            .unwrap()
            .last_outcome
            .unwrap()
            .to_string()
            .contains("HOOK_FAILED")
    );
}

#[cfg(feature = "monty")]
#[tokio::test]
async fn successive_reloads_replace_pending_monty_state_with_latest_row() {
    for reenable in [false, true] {
        let clock = Arc::new(crate::ManualClock::new(
            "2026-12-05T00:00:00Z".parse().unwrap(),
        ));
        let store = Arc::new(crate::CronStorage::new(
            crate::test_adapter::TestAdapter::default(),
            crate::ScheduleLimits::default(),
        ));
        let at = Timestamp::from_datetime(clock.now());
        let row = store
            .create(
                &crate::NewSchedule {
                    spec: crate::ScheduleSpec::with_hook(
                        "reload-feed",
                        "* * * * *",
                        std::time::Duration::from_secs(10),
                        serde_json::json!({}),
                        HookTarget::monty("pass").unwrap(),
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
        let (_shutdown_tx, shutdown) = oneshot::channel();
        let mut worker = Worker::new(WorkerParts {
            store,
            clock: Arc::clone(&clock),
            job: Arc::new(ExpiryJob),
            policy: MissedTickPolicy::Coalesce,
            coord: Arc::clone(&coord),
            environment: Arc::new(crate::HookEnvironmentHost::new()),
            hosts: Arc::new(crate::MontyHostRegistry::new()),
            controller: Arc::new(crate::operation::Controller::new()),
            cooperative: false,
            reload_poll: std::time::Duration::from_secs(30),
            shutdown,
        });
        let (release, held) = oneshot::channel();
        let handle = tokio::spawn(async move {
            held.await.expect("release held feed");
            crate::monty_run::FeedDone {
                session: None,
                result: crate::monty_run::FeedResult::Continue,
            }
        });
        worker.slots.push(Slot {
            schedule: row.clone(),
            next: Some(clock.now()),
            queued: Queued::None,
            last_skipped: None,
            run: Some(InFlight {
                correlation: None,
                handle: Some(RunHandle::Monty(handle)),
                deadline: clock.monotonic_now(),
                guard: Some(MontyFeedGuard::enter(&coord)),
            }),
        });
        if reenable {
            let mut disabled = row.clone();
            disabled.enabled = false;
            worker.merge(vec![disabled]).await;
            assert!(matches!(worker.slots[0].queued, Queued::Disable));
            worker.merge(vec![row.clone()]).await;
            assert!(matches!(worker.slots[0].queued, Queued::Replace(_)));
        } else {
            let mut replacement = row.clone();
            replacement.generation = crate::Generation::new(2).unwrap();
            worker.merge(vec![replacement]).await;
            assert!(matches!(worker.slots[0].queued, Queued::Replace(_)));
            worker.merge(vec![]).await;
            assert!(matches!(worker.slots[0].queued, Queued::Delete));
        }
        release.send(()).unwrap();
        let (index, result, guard) =
            tokio::time::timeout(crate::ManualClock::HANG_GUARD, finished(&mut worker.slots))
                .await
                .expect("held feed join guard");
        worker.on_finished(index, result, guard).await;
        if reenable {
            assert_eq!(worker.slots.len(), 1);
            assert_eq!(worker.slots[0].schedule.generation, row.generation);
            assert!(worker.slots[0].schedule.enabled && worker.slots[0].run.is_none());
        } else {
            assert!(
                worker.slots.is_empty(),
                "deleted replacement must not restart"
            );
        }
        assert_eq!(coord.feeds.load(std::sync::atomic::Ordering::Acquire), 0);
    }
}
