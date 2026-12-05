//! Active ownership regressions; an idle worker cannot establish these joins.

use super::*;
use sc_command::observability::{CanonicalLog, RecordingCanonicalLog, SharedCanonicalLog};
use sc_observability_types::{LogEvent, ServiceName, v2};
use std::future::Future;

fn logger() -> Arc<RecordingCanonicalLog> {
    Arc::new(RecordingCanonicalLog::new(
        ServiceName::new("lifecycle").expect("service"),
    ))
}

pub(super) struct TimeoutSignalLog {
    pub(super) recording: RecordingCanonicalLog,
    pub(super) timed_out: watch::Sender<bool>,
}

impl CanonicalLog for TimeoutSignalLog {
    fn service_name(&self) -> &ServiceName {
        self.recording.service_name()
    }

    fn emit(&self, event: LogEvent) -> Result<(), v2::EventError> {
        let timeout = matches!(
            event.action.as_str(),
            "shutdown.worker_timeout" | "shutdown.deadline_exceeded"
        );
        self.recording.emit(event)?;
        if timeout {
            self.timed_out.send_replace(true);
        }
        Ok(())
    }
}

#[tokio::test]
async fn shutdown_timeout_joins_active_store_before_releasing_real_logger() {
    let root = tempfile::tempdir().expect("root");
    let (timed_out, mut timeout_seen) = watch::channel(false);
    let log = Arc::new(TimeoutSignalLog {
        recording: RecordingCanonicalLog::new(ServiceName::new("lifecycle").expect("service")),
        timed_out,
    });
    let lifetime = Arc::downgrade(&log);
    let inner = SqliteScheduleStore::open_with_logger(
        root.path().join("cron.db"),
        ScheduleLimits::default(),
        log.clone(),
    )
    .expect("real store");
    let store = Arc::new(RecordingStore::from_inner(inner));
    let clock = Arc::new(ManualClock::new(at("2026-10-19T00:00:00Z")));
    let scheduler = Scheduler::new_with_logger(
        store.clone(),
        clock,
        Arc::new(SeqJitter::default()),
        log.clone(),
    );
    let open = store.gate_next_list();
    let worker = scheduler.spawn_worker(Arc::new(TestJob::default()));
    store.wait_listing(1).await;
    drop(scheduler);
    drop(store);
    drop(log);
    let mut shutdown =
        Box::pin(worker.shutdown(tokio::time::Instant::now() - Duration::from_secs(1)));
    std::future::poll_fn(|context| {
        assert!(
            shutdown.as_mut().poll(context).is_pending(),
            "shutdown must join the active blocking store after its deadline"
        );
        std::task::Poll::Ready(())
    })
    .await;
    tokio::select! {
        seen = tokio::time::timeout(WAIT, timeout_seen.wait_for(|seen| *seen)) => {
            seen.expect("timeout event guard").expect("timeout signal sender");
        }
        result = &mut shutdown => panic!("shutdown returned before gated store: {result}"),
    }
    assert!(
        lifetime.upgrade().is_some(),
        "real SQLite store still owns injected logger while gated"
    );
    open.send(()).expect("open gate");
    assert!(
        !tokio::time::timeout(WAIT, shutdown)
            .await
            .expect("physical store join")
    );
    assert!(
        lifetime.upgrade().is_none(),
        "no injected logger Arc survives shutdown return"
    );
}

/// A child destructor held in flight after cancellation, retaining the actual logger.
struct ChildDrop {
    entered: Option<tokio::sync::oneshot::Sender<()>>,
    release: std::sync::mpsc::Receiver<()>,
    _logger: SharedCanonicalLog,
}

impl Drop for ChildDrop {
    fn drop(&mut self) {
        if let Some(entered) = self.entered.take() {
            let _ = entered.send(());
        }
        let _ = self.release.recv_timeout(WAIT);
    }
}

struct GatedChild {
    entered: watch::Sender<bool>,
    guard: Mutex<Option<ChildDrop>>,
}

#[async_trait]
impl Job for GatedChild {
    async fn should_stop(&self, _: &Value) -> StopDecision {
        StopDecision::Continue
    }

    async fn run(&self, _: &Value, _: Instant) -> RunOutcome {
        let _guard = self.guard.lock().expect("guard").take().expect("one child");
        self.entered.send_replace(true);
        std::future::pending().await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_timeout_joins_cancelled_child_before_releasing_logger() {
    let log = logger();
    let lifetime = Arc::downgrade(&log);
    let (dropping, dropped) = tokio::sync::oneshot::channel();
    let (open, release) = std::sync::mpsc::channel();
    let job = Arc::new(GatedChild {
        entered: watch::Sender::new(false),
        guard: Mutex::new(Some(ChildDrop {
            entered: Some(dropping),
            release,
            _logger: log.clone(),
        })),
    });
    let store = Arc::new(RecordingStore::new());
    let clock = Arc::new(ManualClock::new(at("2026-10-19T00:00:00Z")));
    let scheduler = Scheduler::new_with_logger(
        store,
        clock.clone(),
        Arc::new(SeqJitter::default()),
        log.clone(),
    );
    scheduler
        .start(spec("active-child", "0 * * * * *", 20))
        .expect("schedule");
    let parks = clock.parks();
    let worker = scheduler.spawn_worker(job.clone());
    clock.wait_parks_above(parks).await;
    clock.advance(chrono::Duration::seconds(60));
    wait_on(&job.entered, "active child", |entered| *entered).await;
    drop(job);
    drop(scheduler);
    drop(log);
    let mut shutdown =
        tokio::spawn(worker.shutdown(tokio::time::Instant::now() - Duration::from_secs(1)));
    tokio::time::timeout(WAIT, dropped)
        .await
        .expect("cancellation bound")
        .expect("child dropping");
    std::future::poll_fn(|context| {
        assert!(
            std::pin::Pin::new(&mut shutdown).poll(context).is_pending(),
            "shutdown cannot finish before child destruction joins"
        );
        std::task::Poll::Ready(())
    })
    .await;
    assert!(
        lifetime.upgrade().is_some(),
        "active child still owns logger"
    );
    open.send(()).expect("release child destruction");
    assert!(
        !tokio::time::timeout(WAIT, shutdown)
            .await
            .expect("child joined")
            .expect("shutdown task")
    );
    assert!(
        lifetime.upgrade().is_none(),
        "no injected logger Arc survives child join"
    );
}

#[tokio::test]
async fn shutdown_deadline_aborts_a_hung_run_and_records_nothing() {
    let mut fixture = Fixture::new();
    let (timed_out, mut timeout_seen) = watch::channel(false);
    let log = Arc::new(TimeoutSignalLog {
        recording: RecordingCanonicalLog::new(ServiceName::new("hung-run").unwrap()),
        timed_out,
    });
    fixture.scheduler = Scheduler::new_with_logger(
        fixture.store.clone(),
        fixture.clock.clone(),
        fixture.jitter.clone(),
        log,
    );
    let schedule = fixture.start(fixture.spec("hung"));
    fixture.job.then(Behavior::Hang);
    let worker = fixture.worker().await;
    fixture.step(60).await;
    fixture.job.wait_entered(1).await;

    // Hold a real reload so worker completion cannot race the outer timeout.
    let listed = *fixture.store.listing.borrow();
    let open = fixture.store.gate_next_list();
    fixture.start(fixture.spec("second"));
    fixture.store.wait_listing(listed + 1).await;
    // Declared expired cutoff: no elapsed-time or host-speed assertion.
    // The real blocking reload remains held until the waiter reports it.
    let cutoff = tokio::time::Instant::now() - Duration::from_secs(1);
    let mut shutdown = Box::pin(worker.shutdown(cutoff));
    std::future::poll_fn(|context| {
        assert!(shutdown.as_mut().poll(context).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    tokio::time::timeout(WAIT, async {
        tokio::select! {
            seen = timeout_seen.wait_for(|seen| *seen) => { seen.expect("waiter crossed cutoff"); }
            result = &mut shutdown => panic!("shutdown returned before held reload: {result}"),
        }
    })
    .await
    .expect("waiter cutoff witness hung while reload held");
    open.send(()).expect("release reload after waiter cutoff");
    let stopped = tokio::time::timeout(WAIT, shutdown)
        .await
        .expect("physical worker join hung");
    assert!(!stopped, "the hung run outlives the shutdown deadline");
    fixture.job.wait_dropped(1).await;
    assert_eq!(fixture.row(&schedule).last_outcome, None);
}
