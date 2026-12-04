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
async fn drain_expires_a_run_when_the_manual_clock_reaches_its_deadline() {
    let clock = Arc::new(crate::ManualClock::new(DateTime::<Utc>::UNIX_EPOCH));
    let store = Arc::new(
        crate::SqliteScheduleStore::open_in_memory(crate::ScheduleLimits::default()).unwrap(),
    );
    let scheduler = crate::Scheduler::new(
        Arc::clone(&store),
        Arc::clone(&clock),
        Arc::new(crate::SystemJitter),
    );
    let row = scheduler
        .start(
            crate::ScheduleSpec::new(
                "drain-deadline",
                "* * * * *",
                Duration::from_secs(5),
                serde_json::json!({}),
            )
            .unwrap(),
        )
        .unwrap();
    let (_shutdown_tx, shutdown) = oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: Arc::clone(&store),
        clock: Arc::clone(&clock),
        job: Arc::new(ExpiryJob),
        policy: MissedTickPolicy::Coalesce,
        coord: Arc::new(RunCoord::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        #[cfg(feature = "monty")]
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        controller: Arc::new(crate::operation::Controller::new(clock.clone())),
        cooperative: false,
        shutdown,
        reload_poll: Duration::from_secs(30),
    });
    worker.slots.push(Slot {
        next: row.next_run_at.map(|at| at.as_datetime()),
        schedule: row.clone(),
        run: Some(InFlight {
            correlation: None,
            handle: Some(RunHandle::Abortable(tokio::spawn(std::future::pending::<
                Report,
            >()))),
            deadline: clock.monotonic_now() + Duration::from_secs(5),
            guard: None,
        }),
        queued: Queued::None,
        last_skipped: None,
    });
    let drain = tokio::spawn(async move { worker.drain().await });
    clock.wait_parks_above(0).await;
    clock.advance(chrono::Duration::seconds(6));
    tokio::time::timeout(crate::ManualClock::HANG_GUARD, drain)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        store.get(row.id).unwrap().unwrap().last_outcome,
        Some(RunOutcome::TimedOut)
    );
}

#[tokio::test]
async fn expiry_rechecks_time_after_joining_each_run() {
    let clock = Arc::new(crate::ManualClock::new(DateTime::<Utc>::UNIX_EPOCH));
    let store = Arc::new(
        crate::SqliteScheduleStore::open_in_memory(crate::ScheduleLimits::default()).unwrap(),
    );
    let scheduler = crate::Scheduler::new(
        Arc::clone(&store),
        Arc::clone(&clock),
        Arc::new(crate::SystemJitter),
    );
    let job: Arc<dyn Job> = Arc::new(ExpiryJob);
    let (_shutdown_tx, shutdown) = oneshot::channel();
    let mut worker = Worker::new(WorkerParts {
        store: Arc::clone(&store),
        clock: Arc::clone(&clock),
        job,
        policy: MissedTickPolicy::Coalesce,
        coord: Arc::new(RunCoord::new()),
        environment: Arc::new(crate::HookEnvironmentHost::new()),
        #[cfg(feature = "monty")]
        hosts: Arc::new(crate::MontyHostRegistry::new()),
        controller: Arc::new(crate::operation::Controller::new(clock.clone())),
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
            .start(
                crate::ScheduleSpec::new(
                    &format!("expiry-{index}"),
                    "* * * * *",
                    Duration::from_secs(5),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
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
    worker.expire().await;
    assert!(worker.slots.iter().all(|slot| slot.run.is_none()));
    for slot in &worker.slots {
        assert_eq!(
            store.get(slot.schedule.id).unwrap().unwrap().last_outcome,
            Some(RunOutcome::TimedOut)
        );
    }
}
