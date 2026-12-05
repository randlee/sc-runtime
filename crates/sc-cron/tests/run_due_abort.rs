#![cfg(all(feature = "async", feature = "blocking"))]

//! Dropping `Scheduler::run_due_with`'s future aborts the runs it started
//! (as a stopped worker's are), so a caller stopped by a signal leaves no
//! run detached (RBP-F016).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use async_trait::async_trait;
use common::Fixture;
use sc_cron::{Job, StopDecision};
use serde_json::Value;
use tokio::sync::Notify;

/// Sets its flag when dropped: the run's future was dropped (aborted).
struct DroppedFlag(Arc<AtomicBool>, Arc<Notify>);

impl Drop for DroppedFlag {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        self.1.notify_one();
    }
}

/// A run that says it started, then never ends on its own.
struct Hangs {
    started: Arc<Notify>,
    dropped: Arc<AtomicBool>,
    dropped_signal: Arc<Notify>,
}

#[async_trait]
impl Job for Hangs {
    async fn should_stop(&self, _payload: &Value) -> StopDecision {
        StopDecision::Continue
    }

    async fn run(&self, _payload: &Value, _deadline: Instant) -> sc_cron::RunOutcome {
        let _guard = DroppedFlag(Arc::clone(&self.dropped), Arc::clone(&self.dropped_signal));
        self.started.notify_one();
        std::future::pending::<()>().await;
        sc_cron::RunOutcome::Ok
    }
}

/// The run is aborted with the dropped caller. Planted negative: the same
/// run on a bare spawned task, its handle dropped, is detached and keeps
/// going (what `run_due_with` did before RBP-F016).
#[tokio::test]
async fn dropping_run_due_with_aborts_the_runs_it_started() {
    let fixture = Fixture::new();
    let _due = fixture.start(fixture.spec("due"));
    fixture.clock.advance(chrono::Duration::seconds(60));
    let started = Arc::new(Notify::new());
    let dropped = Arc::new(AtomicBool::new(false));
    let dropped_signal = Arc::new(Notify::new());
    let job: Arc<dyn Job> = Arc::new(Hangs {
        started: Arc::clone(&started),
        dropped: Arc::clone(&dropped),
        dropped_signal: Arc::clone(&dropped_signal),
    });
    let run = fixture.scheduler.run_due(job);
    tokio::time::timeout(common::FAILURE_GUARD, async {
        tokio::select! {
            _ = run => panic!("the hanging run never ends by itself"),
            () = started.notified() => {}
        }
    })
    .await
    .expect("run_due never reached the controlled job");
    // `run` is dropped here: its runs must be aborted.
    tokio::time::timeout(common::FAILURE_GUARD, dropped_signal.notified())
        .await
        .expect("aborted run did not drop");
    assert!(dropped.load(Ordering::SeqCst), "the run was left detached");

    let detached_flag = Arc::new(AtomicBool::new(false));
    let detached_started = Arc::new(Notify::new());
    let detached_dropped = Arc::new(Notify::new());
    let detached = Arc::new(Hangs {
        started: Arc::clone(&detached_started),
        dropped: Arc::clone(&detached_flag),
        dropped_signal: Arc::clone(&detached_dropped),
    });
    let handle = tokio::spawn({
        let detached = Arc::clone(&detached);
        async move { detached.run(&Value::Null, Instant::now()).await }
    });
    let abort = handle.abort_handle();
    drop(handle);
    tokio::time::timeout(common::FAILURE_GUARD, detached_started.notified())
        .await
        .expect("detached run did not start");
    assert!(
        !detached_flag.load(Ordering::SeqCst),
        "a dropped bare handle detaches its task"
    );
    abort.abort();
    tokio::time::timeout(common::FAILURE_GUARD, detached_dropped.notified())
        .await
        .expect("detached run did not drop after abort");
}
