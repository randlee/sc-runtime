#![cfg(all(feature = "async", feature = "blocking"))]

//! A hook target stored on each schedule row, and the one-shot run of what is
//! due (`Scheduler::run_due`), through the public API on a manual clock over
//! the recording store.
//!
//! The Python rows use the stub module of `common`, run by `python3`, so the
//! tests that need one run on Unix.

#![expect(
    clippy::clone_on_ref_ptr,
    reason = "test code: the Arcs are cloned for each closure"
)]

mod common;

use std::sync::Arc;

use common::{Fixture, ScriptedJob, StopScript, shutdown, ts};
use sc_cron::{RunOutcome, ScheduleSpec, StopDecision};

/// A Rust row runs the worker's job.
#[tokio::test]
async fn a_resolved_row_runs_its_target() {
    let fixture = Fixture::new();
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("resolved"));
    let parks = fixture.clock.parks();
    let worker = fixture.scheduler.spawn_worker(job.clone());
    fixture.clock.wait_parks_above(parks).await;
    fixture.step(60).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    shutdown(worker).await;
    assert_eq!(job.runs(), 1);
}

/// `run_due` runs a due row and leaves a row that is not due alone.
#[tokio::test]
async fn run_due_runs_what_is_due_and_skips_what_is_not() {
    let fixture = Fixture::new();
    let job = Arc::new(ScriptedJob::new());
    let due = fixture.start(fixture.spec("due"));
    let later = fixture.start(
        sc_cron::ScheduleSpec::new(
            "later",
            "0 0 * * * *",
            std::time::Duration::from_secs(20),
            serde_json::json!({}),
        )
        .expect("spec"),
    );
    // 00:01:00: `due` (every minute) is due, `later` (hourly) is not.
    fixture.clock.advance(chrono::Duration::seconds(60));
    let runs = fixture
        .scheduler
        .run_due(job.clone())
        .await
        .expect("run due");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].name, due.spec.name);
    assert_eq!(runs[0].outcome, RunOutcome::Ok);
    assert_eq!(job.runs(), 1);
    let ran = fixture.row(&due);
    assert_eq!(ran.last_outcome, Some(RunOutcome::Ok));
    assert_eq!(ran.next_run_at, Some(common::ts("2026-10-19T00:02:00Z")));
    let untouched = fixture.row(&later);
    assert_eq!(untouched.last_outcome, None);
    assert_eq!(untouched.next_run_at, later.next_run_at);
}

/// A stop check that disables records the refusal, leaves the row active,
/// and does not run that occurrence again when the row is enabled.
#[tokio::test]
async fn run_due_disable_does_not_replay_or_end_the_schedule() {
    let fixture = Fixture::new();
    let job = Arc::new(ScriptedJob::new());
    job.then_stop(StopScript::Decide(StopDecision::Disable("quiet".into())));
    let due = fixture.start(fixture.spec("due"));
    fixture.clock.advance(chrono::Duration::seconds(60));
    let runs = fixture
        .scheduler
        .run_due(job.clone())
        .await
        .expect("run due");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].outcome, RunOutcome::Refused("quiet".into()));
    assert_eq!(job.runs(), 0);
    let row = fixture.row(&due);
    assert!(row.is_active() && !row.enabled, "{row:?}");
    assert_eq!(row.stop_reason, None);
    assert_eq!(row.next_run_at, Some(ts("2026-10-19T00:02:00Z")));
    fixture
        .scheduler
        .set_enabled(&due.spec.name, true)
        .expect("enable");
    let again = fixture.scheduler.run_due(job).await.expect("again");
    assert!(again.is_empty(), "{again:?}");

    let once = Fixture::new();
    let job = Arc::new(ScriptedJob::new());
    job.then_stop(StopScript::Decide(StopDecision::Disable("quiet".into())));
    let finite = once.start(
        ScheduleSpec::new(
            "finite",
            "0 0 1 20 10 * 2026",
            std::time::Duration::from_secs(20),
            serde_json::json!({}),
        )
        .expect("spec"),
    );
    once.clock.advance(chrono::Duration::seconds(25 * 60 * 60));
    let runs = once.scheduler.run_due(job.clone()).await.expect("run due");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(job.runs(), 0);
    let row = once.row(&finite);
    assert!(row.is_active() && !row.enabled, "{row:?}");
    assert_eq!(row.stop_reason, None);
    once.scheduler
        .set_enabled(&finite.spec.name, true)
        .expect("enable");
    let again = once.scheduler.run_due(job).await.expect("again");
    assert!(again.is_empty(), "{again:?}");
    let row = once.row(&finite);
    assert!(row.is_active() && row.enabled, "{row:?}");
}

/// A final run whose ending write failed stays active. The next `run_due`
/// ends it and does not run the hook again.
#[tokio::test]
async fn run_due_ends_a_recorded_final_run_whose_stop_did_not_commit() {
    let fixture = Fixture::new();
    let job = Arc::new(ScriptedJob::new());
    let finite = fixture.start(
        ScheduleSpec::new(
            "finite",
            "0 0 1 20 10 * 2026",
            std::time::Duration::from_secs(20),
            serde_json::json!({}),
        )
        .expect("spec"),
    );
    fixture
        .clock
        .advance(chrono::Duration::seconds(25 * 60 * 60));
    fixture.store.fail_next_stop();
    let runs = fixture
        .scheduler
        .run_due(job.clone())
        .await
        .expect("run due");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].outcome, RunOutcome::Ok);
    assert_eq!(job.runs(), 1);
    let row = fixture.row(&finite);
    assert!(row.is_active() && row.enabled, "{row:?}");
    assert_eq!(row.last_outcome, Some(RunOutcome::Ok));
    assert_eq!(row.stop_reason, None);

    let again = fixture.scheduler.run_due(job.clone()).await.expect("again");
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(job.runs(), 1, "the recorded occurrence is not run again");
    let row = fixture.row(&finite);
    assert!(!row.is_active(), "{row:?}");
    assert_eq!(row.stop_reason.as_deref(), Some("no future occurrence"));
}

#[cfg(unix)]
mod python {
    use super::*;
    use common::Stub;

    /// One table holds a Rust row and a Python row; each runs its own target.
    #[tokio::test]
    async fn one_table_runs_a_rust_row_and_a_python_row_each_with_its_own_target() {
        let fixture = Fixture::new();
        let stub = Stub::new();
        stub.reply("stop", r#"{"action": "continue"}"#);
        let job = Arc::new(ScriptedJob::new());
        let rust_row = fixture.start(fixture.spec("rust-row"));
        let python_row = fixture.start(fixture.python_spec("python-row", stub.module()));
        let parks = fixture.clock.parks();
        let worker = fixture.scheduler.spawn_worker(job.clone());
        fixture.clock.wait_parks_above(parks).await;
        fixture.step(60).await;
        fixture.store.wait_recorded(&rust_row, RunOutcome::Ok).await;
        fixture
            .store
            .wait_recorded(&python_row, RunOutcome::Ok)
            .await;
        shutdown(worker).await;
        assert_eq!(job.runs(), 1, "the Rust row ran its job once");
        let events: Vec<String> = stub
            .calls()
            .iter()
            .map(|c| {
                let v: serde_json::Value = serde_json::from_str(&c.stdin).expect("stdin");
                v["event"].as_str().unwrap_or_default().to_owned()
            })
            .collect();
        assert_eq!(
            events,
            ["cron.stop", "cron.tick"],
            "the Python row ran its module"
        );
    }
}

/// A late penultimate completion must not consume the final occurrence.
#[tokio::test]
async fn late_completion_does_not_skip_the_final_occurrence() {
    use async_trait::async_trait;
    use sc_cron::{Job, StopDecision};
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use tokio::sync::Notify;

    struct ControlledJob {
        calls: AtomicUsize,
        started: Notify,
        release: Notify,
    }
    #[async_trait]
    impl Job for ControlledJob {
        async fn should_stop(&self, _: &Value) -> StopDecision {
            StopDecision::Continue
        }
        async fn run(&self, _: &Value, _: Instant) -> RunOutcome {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.started.notify_one();
                self.release.notified().await;
            }
            RunOutcome::Ok
        }
    }
    let fixture = Fixture::new();
    let schedule = fixture.start(
        ScheduleSpec::new(
            "finite-two",
            "0 0 1,2 20 10 * 2026",
            Duration::from_secs(7200),
            serde_json::json!({}),
        )
        .expect("finite expression"),
    );
    let job = Arc::new(ControlledJob {
        calls: AtomicUsize::new(0),
        started: Notify::new(),
        release: Notify::new(),
    });
    fixture.clock.advance(chrono::Duration::hours(25));
    let first = fixture.scheduler.run_due(job.clone());
    tokio::pin!(first);
    tokio::time::timeout(common::FAILURE_GUARD, async {
        tokio::select! {
            _ = &mut first => panic!("first run completed before release"),
            () = job.started.notified() => {}
        }
    })
    .await
    .expect("first run started");
    fixture.clock.advance(chrono::Duration::hours(1));
    job.release.notify_one();
    assert_eq!(first.await.expect("first run").len(), 1);
    let after_first = fixture.row(&schedule);
    assert_eq!(
        after_first.last_occurrence_at,
        Some(ts("2026-10-20T01:00:00Z"))
    );
    assert_eq!(after_first.next_run_at, Some(ts("2026-10-20T02:00:00Z")));
    assert_eq!(
        fixture
            .scheduler
            .run_due(job.clone())
            .await
            .expect("final run")
            .len(),
        1
    );
    assert_eq!(job.calls.load(Ordering::SeqCst), 2);
    let ended = fixture.row(&schedule);
    assert_eq!(ended.last_occurrence_at, Some(ts("2026-10-20T02:00:00Z")));
    assert!(!ended.is_active());
    assert!(
        fixture
            .scheduler
            .run_due(job.clone())
            .await
            .expect("no replay")
            .is_empty()
    );
    assert_eq!(job.calls.load(Ordering::SeqCst), 2);
}
