#![cfg(test)]
use super::*;
use crate::async_store::{AsyncStore, Reply, Request, sealed::Sealed};
use crate::{
    CronStorage, ManualClock, NewSchedule, ScheduleLimits, ScheduleSpec, StoreError, StoreErrorKind,
};
use std::sync::atomic::{AtomicUsize, Ordering};

struct UncertainEnd {
    inner: Arc<CronStorage>,
    stops: AtomicUsize,
    reads: AtomicUsize,
}
impl AsyncStore for UncertainEnd {
    fn limits(&self) -> ScheduleLimits {
        self.inner.limits()
    }
}
impl Sealed for UncertainEnd {
    fn execute(
        self: Arc<Self>,
        request: Request,
        context: Option<crate::StoreOperationContext>,
    ) -> Reply {
        if matches!(request, Request::Stop(..)) {
            self.stops.fetch_add(1, Ordering::SeqCst);
            // The producer did not commit, but its caller has no terminal
            // evidence. Reconciliation must read the unchanged real row.
            return Box::pin(async {
                Err(
                    StoreError::new(StoreErrorKind::Indeterminate, "controlled stop outcome")
                        .into(),
                )
            });
        }
        if matches!(request, Request::List) {
            self.reads.fetch_add(1, Ordering::SeqCst);
        }
        Arc::clone(&self.inner).execute(request, context)
    }
}
struct CountJob(AtomicUsize);
#[async_trait::async_trait]
impl Job for CountJob {
    async fn should_stop(&self, _: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
    async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
        self.0.fetch_add(1, Ordering::SeqCst);
        RunOutcome::Ok
    }
}
fn worker<S: AsyncStore + 'static>(
    store: Arc<S>,
    clock: Arc<ManualClock>,
    job: Arc<CountJob>,
) -> (
    Worker<ManualClock>,
    oneshot::Sender<Option<tokio::time::Instant>>,
) {
    let controller = Arc::new(crate::operation::Controller::new());
    controller.bind_runtime(tokio::runtime::Handle::current());
    let (shutdown, receiver) = oneshot::channel();
    (
        Worker::new(WorkerParts {
            store,
            clock,
            job,
            controller,
            coord: Arc::new(RunCoord::new()),
            environment: Arc::new(crate::HookEnvironmentHost::new()),
            #[cfg(feature = "monty")]
            hosts: Arc::new(crate::MontyHostRegistry::new()),
            policy: MissedTickPolicy::Coalesce,
            cooperative: true,
            reload_poll: Duration::from_secs(5),
            shutdown: receiver,
        }),
        shutdown,
    )
}
async fn final_occurrence_case() {
    let clock = Arc::new(ManualClock::new("2026-10-19T00:00:00Z".parse().unwrap()));
    let memory = sc_storage::conformance::MemoryStorage::new();
    let inner = Arc::new(CronStorage::new(memory, ScheduleLimits::default()));
    let spec = ScheduleSpec::new(
        "one-final",
        "0 1 0 19 10 * 2026",
        Duration::from_secs(20),
        serde_json::json!({}),
    )
    .unwrap();
    let due = "2026-10-19T00:01:00Z".parse::<Timestamp>().unwrap();
    let schedule = inner
        .create(
            &NewSchedule {
                spec,
                jitter: Duration::ZERO,
                next_run_at: due,
            },
            Timestamp::from_datetime(clock.now()),
        )
        .await
        .unwrap();
    let store = Arc::new(UncertainEnd {
        inner,
        stops: AtomicUsize::new(0),
        reads: AtomicUsize::new(0),
    });
    let job = Arc::new(CountJob(AtomicUsize::new(0)));
    let (mut worker, _shutdown) = worker(Arc::clone(&store), Arc::clone(&clock), Arc::clone(&job));
    worker.reload().await;
    assert_eq!(worker.slots.len(), 1);
    clock.advance(chrono::Duration::seconds(60));
    worker.launch_due(clock.now()).await;
    let (index, report, guard) = finished(&mut worker.slots).await;
    worker.on_finished(index, report, guard).await;
    assert_eq!(job.0.load(Ordering::SeqCst), 1);
    assert_eq!(store.stops.load(Ordering::SeqCst), 1);
    let row = store.inner.get(schedule.id).await.unwrap().unwrap();
    assert!(row.is_active());
    assert_eq!(row.next_run_at, Some(due));
    assert_eq!(row.last_outcome, Some(RunOutcome::Ok));
    for _ in 0..2 {
        clock.advance(chrono::Duration::seconds(5));
        assert!(worker.poll_is_due(clock.now()));
        worker.reload().await;
        worker.retry_ends().await;
        assert!(
            worker.slots.is_empty(),
            "an uncertain ending must suppress final-occurrence replay"
        );
        worker.launch_due(clock.now()).await;
        assert_eq!(job.0.load(Ordering::SeqCst), 1);
        assert_eq!(
            store.stops.load(Ordering::SeqCst),
            1,
            "do not retry an admitted uncertain write"
        );
    }
    assert_eq!(store.reads.load(Ordering::SeqCst), 3);
    // An externally confirmed ending and restart creates a new generation;
    // read-only reconciliation releases the old suppression, not the new run.
    store
        .inner
        .stop(
            schedule.id,
            schedule.generation,
            Timestamp::from_datetime(clock.now()),
            "external confirmation",
        )
        .await
        .unwrap();
    let next = Timestamp::from_datetime(clock.now() + chrono::Duration::seconds(1));
    let restarted = store
        .inner
        .create(
            &NewSchedule {
                spec: ScheduleSpec::new(
                    "one-final",
                    "* * * * * *",
                    Duration::from_secs(20),
                    serde_json::json!({}),
                )
                .unwrap(),
                jitter: Duration::ZERO,
                next_run_at: next,
            },
            Timestamp::from_datetime(clock.now()),
        )
        .await
        .unwrap();
    assert_eq!(restarted.id, schedule.id);
    assert_ne!(restarted.generation, schedule.generation);
    worker.reload().await;
    assert_eq!(worker.slots.len(), 1);
    clock.advance(chrono::Duration::seconds(1));
    worker.launch_due(clock.now()).await;
    let (index, report, guard) = finished(&mut worker.slots).await;
    worker.on_finished(index, report, guard).await;
    assert_eq!(job.0.load(Ordering::SeqCst), 2);
    assert_eq!(store.stops.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn reload_does_not_replay_a_final_occurrence_after_an_uncertain_end() {
    tokio::time::timeout(ManualClock::HANG_GUARD, final_occurrence_case())
        .await
        .expect("worker reconciliation hang guard");
}

#[tokio::test]
async fn fresh_worker_never_replays_a_recorded_final_occurrence() {
    tokio::time::timeout(ManualClock::HANG_GUARD, async {
        for (outcome, expected_stops) in [
            (RunOutcome::Ok, 1),
            (RunOutcome::Refused("disabled".into()), 0),
        ] {
            let clock = Arc::new(ManualClock::new("2026-10-19T00:01:00Z".parse().unwrap()));
            let memory = sc_storage::conformance::MemoryStorage::new();
            let inner = Arc::new(CronStorage::new(memory, ScheduleLimits::default()));
            let due: Timestamp = "2026-10-19T00:01:00Z".parse().unwrap();
            let schedule = inner
                .create(
                    &NewSchedule {
                        spec: ScheduleSpec::new(
                            "final",
                            "0 1 0 19 10 * 2026",
                            Duration::from_secs(20),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: Duration::ZERO,
                        next_run_at: due,
                    },
                    due,
                )
                .await
                .unwrap();
            if let RunOutcome::Refused(reason) = &outcome {
                assert!(
                    inner
                        .change(
                            schedule.id,
                            schedule.generation,
                            crate::storage::Change::Disable(due, Some(due), reason.clone()),
                            None
                        )
                        .await
                        .unwrap()
                );
                assert!(inner.set_enabled(&schedule.spec.name, true).await.unwrap());
            } else {
                assert!(
                    inner
                        .record_run(schedule.id, schedule.generation, due, due, &outcome)
                        .await
                        .unwrap()
                );
            }
            let store = Arc::new(UncertainEnd {
                inner,
                stops: AtomicUsize::new(0),
                reads: AtomicUsize::new(0),
            });
            let job = Arc::new(CountJob(AtomicUsize::new(0)));
            let (mut fresh, _shutdown) =
                worker(Arc::clone(&store), Arc::clone(&clock), Arc::clone(&job));
            fresh.reload().await;
            assert!(
                fresh.slots.is_empty(),
                "recorded final occurrence must not be reloaded"
            );
            fresh.launch_due(clock.now()).await;
            assert_eq!(job.0.load(Ordering::SeqCst), 0);
            assert_eq!(store.stops.load(Ordering::SeqCst), expected_stops);
        }
    })
    .await
    .expect("fresh worker hang guard");
}

struct HoldNextReply {
    inner: Arc<CronStorage>,
    gate: std::sync::Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}
impl AsyncStore for HoldNextReply {
    fn limits(&self) -> ScheduleLimits {
        self.inner.limits()
    }
}
impl Sealed for HoldNextReply {
    fn execute(
        self: Arc<Self>,
        request: Request,
        context: Option<crate::StoreOperationContext>,
    ) -> Reply {
        let gate = if matches!(request, Request::Next(..)) {
            self.gate.lock().unwrap().take()
        } else {
            None
        };
        Box::pin(async move {
            let result = Arc::clone(&self.inner).execute(request, context).await;
            if let Some((entered, release)) = gate {
                entered.send(()).unwrap();
                release.await.unwrap();
            }
            result
        })
    }
}

#[tokio::test]
async fn stop_after_cursor_commit_restores_the_unlaunched_occurrence() {
    tokio::time::timeout(ManualClock::HANG_GUARD, async {
        for supersede in [false, true] {
            let now: Timestamp = "2026-10-19T00:01:00Z".parse().unwrap();
            let clock = Arc::new(ManualClock::new(now.as_datetime()));
            let inner = Arc::new(CronStorage::new(
                sc_storage::conformance::MemoryStorage::new(),
                ScheduleLimits::default(),
            ));
            let schedule = inner
                .create(
                    &NewSchedule {
                        spec: ScheduleSpec::new(
                            "recurring",
                            "0 * * * * *",
                            Duration::from_secs(20),
                            serde_json::json!({}),
                        )
                        .unwrap(),
                        jitter: Duration::ZERO,
                        next_run_at: now,
                    },
                    now,
                )
                .await
                .unwrap();
            let (entered, observed) = oneshot::channel();
            let (release, held) = oneshot::channel();
            let store = Arc::new(HoldNextReply {
                inner: Arc::clone(&inner),
                gate: std::sync::Mutex::new(Some((entered, held))),
            });
            let job = Arc::new(CountJob(AtomicUsize::new(0)));
            let (mut worker, _shutdown) = worker(store, Arc::clone(&clock), Arc::clone(&job));
            worker.reload().await;
            let controller = Arc::clone(&worker.controller);
            let task = tokio::spawn(async move {
                worker.launch_due(clock.now()).await;
                worker
            });
            observed.await.unwrap();
            assert_ne!(
                inner.get(schedule.id).await.unwrap().unwrap().next_run_at,
                Some(now)
            );
            let deadline = Instant::now() + Duration::from_secs(3600);
            controller
                .stop(crate::ShutdownBudget::new(deadline, deadline).unwrap())
                .unwrap();
            let newer: Timestamp = "2026-10-19T00:05:00Z".parse().unwrap();
            if supersede {
                assert!(
                    inner
                        .set_next(schedule.id, schedule.generation, newer)
                        .await
                        .unwrap()
                );
            }
            release.send(()).unwrap();
            let _worker = task.await.unwrap();
            let row = inner.get(schedule.id).await.unwrap().unwrap();
            assert_eq!(row.next_run_at, Some(if supersede { newer } else { now }));
            assert!(row.is_active());
            assert_eq!(job.0.load(Ordering::SeqCst), 0);
        }
    })
    .await
    .expect("cursor restore hang guard");
}

#[tokio::test]
async fn stop_before_final_dispatch_does_not_end_unlaunched_schedule() {
    tokio::time::timeout(ManualClock::HANG_GUARD, async {
        let due: Timestamp = "2026-10-19T00:01:00Z".parse().unwrap();
        let clock = Arc::new(ManualClock::new(due.as_datetime()));
        let inner = Arc::new(CronStorage::new(
            sc_storage::conformance::MemoryStorage::new(),
            ScheduleLimits::default(),
        ));
        let schedule = inner
            .create(
                &NewSchedule {
                    spec: ScheduleSpec::new(
                        "final-refused",
                        "0 1 0 19 10 * 2026",
                        Duration::from_secs(20),
                        serde_json::json!({}),
                    )
                    .unwrap(),
                    jitter: Duration::ZERO,
                    next_run_at: due,
                },
                due,
            )
            .await
            .unwrap();
        let store = Arc::new(UncertainEnd {
            inner: Arc::clone(&inner),
            stops: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
        });
        let job = Arc::new(CountJob(AtomicUsize::new(0)));
        let (mut worker, _shutdown) = worker(Arc::clone(&store), clock, Arc::clone(&job));
        worker.reload().await;
        worker.slots[0].next = None; // The final occurrence has no successor.
        let deadline = Instant::now() + Duration::from_secs(3600);
        worker
            .controller
            .stop(crate::ShutdownBudget::new(deadline, deadline).unwrap())
            .unwrap();
        assert_eq!(
            worker
                .dispatch_selected(0, false, due.as_datetime(), None, &schedule)
                .await,
            None
        );
        assert_eq!(store.stops.load(Ordering::SeqCst), 0);
        assert_eq!(job.0.load(Ordering::SeqCst), 0);
        assert!(inner.get(schedule.id).await.unwrap().unwrap().is_active());
    })
    .await
    .expect("final dispatch hang guard");
}

#[cfg(feature = "blocking")]
#[tokio::test]
async fn blocking_adapter_applies_fenced_cursor_restore() {
    use crate::ScheduleStore;
    let store = Arc::new(crate::BlockingCronStorage::new(
        sc_storage::blocking::conformance::BlockingMemoryStorage::default(),
        ScheduleLimits::default(),
    ));
    let due: Timestamp = "2026-10-19T00:01:00Z".parse().unwrap();
    let later: Timestamp = "2026-10-19T00:02:00Z".parse().unwrap();
    let row = store
        .create(
            &NewSchedule {
                spec: ScheduleSpec::new(
                    "blocking-restore",
                    "0 * * * * *",
                    Duration::from_secs(20),
                    serde_json::json!({}),
                )
                .unwrap(),
                jitter: Duration::ZERO,
                next_run_at: due,
            },
            due,
        )
        .unwrap();
    assert!(store.set_next(row.id, row.generation, later).unwrap());
    let erased: Arc<dyn AsyncStore> = store.clone();
    assert!(
        crate::async_store::change(
            &erased,
            row.id,
            row.generation,
            crate::storage::Change::RestoreNext(later, due),
            None
        )
        .await
        .unwrap()
    );
    assert_eq!(store.get(row.id).unwrap().unwrap().next_run_at, Some(due));
}
