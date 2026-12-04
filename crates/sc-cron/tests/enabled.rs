//! The `enabled` flag (REQ-CRON-0014): `set_enabled` flips only that column,
//! and a disabled schedule never fires. Time is a manual clock.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Fixture, ScriptedJob, StopScript, name, shutdown, ts};
use sc_cron::{CronError, DEFAULT_RELOAD_POLL, RunOutcome, Schedule, StopDecision};

fn rust(job: &Arc<ScriptedJob>) -> Arc<dyn sc_cron::Job> {
    let job: Arc<ScriptedJob> = Arc::clone(job);
    job
}

#[tokio::test]
async fn set_enabled_keeps_expression_payload_generation() {
    let fixture = Fixture::new().await;
    let schedule = fixture.start(fixture.spec("keep")).await;
    assert!(schedule.enabled, "a new schedule is enabled");

    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    let disabled = fixture.row(&schedule).await;
    assert!(!disabled.enabled);
    // Every column but `enabled` is as it was: expression, payload, timeout,
    // generation, id, jitter, creation time, next run and run state.
    assert_eq!(
        disabled,
        Schedule {
            enabled: false,
            ..schedule.clone()
        }
    );

    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, true)
        .await
        .expect("enable");
    assert_eq!(fixture.row(&schedule).await, schedule);
}

#[tokio::test]
async fn set_enabled_leaves_run_state_alone() {
    let fixture = Fixture::new().await;
    let schedule = fixture.start(fixture.spec("state")).await;
    let at = ts("2026-10-19T00:01:30Z");
    fixture
        .store
        .record_run(schedule.id, schedule.generation, at, &RunOutcome::Ok)
        .await
        .expect("record");
    fixture
        .store
        .set_next(schedule.id, schedule.generation, ts("2026-10-19T00:02:00Z"))
        .await
        .expect("next");
    let before = fixture.row(&schedule).await;
    assert_eq!(before.last_run_at, Some(at));
    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    assert_eq!(
        fixture.row(&schedule).await,
        Schedule {
            enabled: false,
            ..before
        }
    );
}

#[tokio::test]
async fn set_enabled_names_a_schedule_that_is_not_active_as_not_found() {
    let fixture = Fixture::new().await;
    let missing = fixture.scheduler.set_enabled(&name("nobody"), false).await;
    assert!(
        matches!(missing, Err(CronError::NotFound(ref schedule)) if schedule.as_str() == "nobody"),
        "{missing:?}"
    );
    assert_eq!(missing.expect_err("missing").code(), "NOT_FOUND");

    let schedule = fixture.start(fixture.spec("ended")).await;
    fixture
        .scheduler
        .stop(schedule.id, schedule.generation, "by hand")
        .await
        .expect("stop");
    let ended = fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await;
    assert!(
        matches!(ended, Err(CronError::NotFound(ref name)) if name.as_str() == "ended"),
        "{ended:?}"
    );
    assert!(
        fixture.row(&schedule).await.enabled,
        "an ended row is untouched"
    );
}

#[tokio::test]
async fn a_restarted_schedule_is_enabled() {
    let fixture = Fixture::new().await;
    let schedule = fixture.start(fixture.spec("again")).await;
    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    fixture
        .scheduler
        .stop(schedule.id, schedule.generation, "by hand")
        .await
        .expect("stop");
    let restarted = fixture.start(fixture.spec("again")).await;
    assert_eq!(restarted.generation.get(), 2);
    assert!(restarted.enabled);
    assert!(fixture.row(&restarted).await.enabled);
}

#[tokio::test]
async fn a_disabled_row_never_fires_and_resumes_when_enabled() {
    let fixture = Fixture::new().await;
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("quiet")).await;
    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    let worker = fixture.worker(rust(&job)).await;

    // Several ticks pass; none runs, and the stored next run is not advanced.
    fixture.step(300).await;
    assert_eq!(job.runs(), 0);
    assert_eq!(job.stop_checks(), 0);
    assert_eq!(
        fixture.row(&schedule).await.next_run_at,
        schedule.next_run_at
    );

    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, true)
        .await
        .expect("enable");
    // The ticks that came due while it was off count as missed, and are
    // replayed as one run under the default policy.
    job.wait_runs(1).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    fixture.step(0).await;
    assert_eq!(job.runs(), 1);
    fixture.step(60).await;
    job.wait_runs(2).await;
    shutdown(worker, &fixture.clock).await;
}

#[tokio::test]
async fn disabling_while_the_worker_runs_stops_the_next_tick() {
    let fixture = Fixture::new().await;
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("live")).await;
    let worker = fixture.worker(rust(&job)).await;
    fixture.step(60).await;
    job.wait_runs(1).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;

    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    fixture.step(180).await;
    shutdown(worker, &fixture.clock).await;
    assert_eq!(job.runs(), 1);
}

#[tokio::test]
async fn a_disable_made_elsewhere_stops_the_next_tick() {
    // Another scheduler or process writes the flag straight to the store, so
    // this worker gets no reload signal. The poll is set too long to matter, so
    // the tick finds the schedule disabled when it stores the next run, and
    // does not launch.
    let fixture = Fixture::with_reload_poll(Duration::from_secs(3600)).await;
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("elsewhere")).await;
    let worker = fixture.worker(rust(&job)).await;
    assert!(
        fixture
            .store
            .set_enabled(&schedule.spec.name, false)
            .await
            .expect("disable")
    );
    fixture.step(60).await;
    fixture.store.wait_next_refused(&schedule).await;
    fixture.step(120).await;
    shutdown(worker, &fixture.clock).await;
    assert_eq!(job.runs(), 0);
    assert_eq!(job.stop_checks(), 0);
}

#[tokio::test]
async fn disabling_cancels_a_run_in_flight_and_records_nothing() {
    let fixture = Fixture::new().await;
    let job = Arc::new(ScriptedJob::new());
    job.then_stop(StopScript::Hang);
    let schedule = fixture.start(fixture.spec("cancel")).await;
    let worker = fixture.worker(rust(&job)).await;
    fixture.step(60).await;
    job.wait_stop_checks(1).await;

    fixture
        .scheduler
        .set_enabled(&schedule.spec.name, false)
        .await
        .expect("disable");
    // The run's deadline passes, but its task is gone: nothing is recorded.
    fixture.step(60).await;
    shutdown(worker, &fixture.clock).await;
    let row = fixture.row(&schedule).await;
    assert_eq!(row.last_outcome, None);
    assert!(row.is_active() && !row.enabled);
}

/// Runs a worker over `fixture`'s store, disables the schedule straight in
/// the store, then enables it straight in the store. Neither write signals the
/// worker. Asserts it stays quiet while disabled and fires again within
/// `bound` of the enable.
#[expect(
    clippy::expect_used,
    reason = "test helper: a failed expectation is the test failure"
)]
async fn enable_made_elsewhere_resumes(fixture: &Fixture, bound: Duration) {
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("poll")).await;
    let worker = fixture.worker(rust(&job)).await;
    fixture.step(60).await;
    job.wait_runs(1).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;

    assert!(
        fixture
            .store
            .set_enabled(&schedule.spec.name, false)
            .await
            .expect("disable")
    );
    // The poll finds the row disabled and the worker drops its slot.
    fixture.step(240).await;
    assert_eq!(job.runs(), 1, "a disabled row does not fire");

    assert!(
        fixture
            .store
            .set_enabled(&schedule.spec.name, true)
            .await
            .expect("enable")
    );
    fixture
        .step(i64::try_from(bound.as_secs()).expect("bound"))
        .await;
    // The ticks missed while it was off are replayed as one run.
    job.wait_runs(2).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    fixture.step(60).await;
    job.wait_runs(3).await;
    shutdown(worker, &fixture.clock).await;
}

#[tokio::test]
async fn an_enable_made_elsewhere_is_noticed_within_the_default_poll() {
    enable_made_elsewhere_resumes(&Fixture::new().await, DEFAULT_RELOAD_POLL).await;
}

#[tokio::test]
async fn an_enable_made_elsewhere_is_noticed_within_a_configured_poll() {
    let bound = Duration::from_secs(10);
    enable_made_elsewhere_resumes(&Fixture::with_reload_poll(bound).await, bound).await;
}

#[tokio::test]
async fn an_enable_made_elsewhere_resumes_a_row_the_stop_check_disabled() {
    let fixture = Fixture::new().await;
    let job = Arc::new(ScriptedJob::new());
    job.then_stop(StopScript::Decide(StopDecision::Disable("quiet".into())));
    let schedule = fixture.start(fixture.spec("paused")).await;
    let worker = fixture.worker(rust(&job)).await;
    fixture.step(60).await;
    fixture.store.wait_disabled(&schedule, "quiet").await;
    assert_eq!(job.runs(), 0);

    assert!(
        fixture
            .store
            .set_enabled(&schedule.spec.name, true)
            .await
            .expect("enable")
    );
    // The poll finds the row enabled; its next run is the following minute.
    fixture
        .step(i64::try_from(DEFAULT_RELOAD_POLL.as_secs()).expect("bound"))
        .await;
    fixture.step(60).await;
    job.wait_runs(1).await;
    shutdown(worker, &fixture.clock).await;
    assert_eq!(job.stop_checks(), 2);
}

/// `Scheduler::set_enabled_many` flips every listed row and refuses a list
/// naming a schedule that is not active, changing nothing (REQ-CRON-0017).
#[tokio::test]
async fn set_enabled_many_flips_every_listed_row_or_none() {
    let fixture = Fixture::new().await;
    let a = fixture.start(fixture.spec("a")).await;
    let b = fixture.start(fixture.spec("b")).await;
    fixture
        .scheduler
        .set_enabled_many(&[(name("a"), false), (name("b"), false)])
        .await
        .expect("flip");
    assert!(!fixture.row(&a).await.enabled && !fixture.row(&b).await.enabled);
    let missing = fixture
        .scheduler
        .set_enabled_many(&[(name("a"), true), (name("nobody"), true)])
        .await;
    assert!(
        matches!(&missing, Err(CronError::NotFound(schedule)) if schedule.as_str() == "nobody"),
        "{missing:?}"
    );
    assert!(!fixture.row(&a).await.enabled, "nothing changed");
}

/// `Scheduler::replace_and_set_enabled` fills the jitter, the next run and
/// the creation time as `start` does, writes the row with its flag and sets
/// the listed flags; an active name is replaced in place (REQ-CRON-0017).
#[tokio::test]
async fn replace_and_set_enabled_writes_the_row_with_its_flag_and_the_listed_flags() {
    let fixture = Fixture::new().await;
    let builtin = fixture.start(fixture.spec("builtin")).await;
    let started = fixture.start(fixture.spec("probe")).await;
    let python = fixture
        .scheduler
        .replace_and_set_enabled(fixture.spec("python"), true, &[(name("builtin"), false)])
        .await
        .expect("write");
    assert!(python.enabled);
    assert!(!fixture.row(&builtin).await.enabled);
    // The same sources as `start`: a stored next run and creation time.
    assert!(python.next_run_at.is_some());
    assert_eq!(python.created_at, started.created_at);
    let replaced = fixture
        .scheduler
        .replace_and_set_enabled(fixture.spec("python"), false, &[(name("builtin"), true)])
        .await
        .expect("replace");
    assert_eq!(
        (replaced.id, replaced.generation.get(), replaced.enabled),
        (python.id, 2, false)
    );
    assert!(fixture.row(&builtin).await.enabled);
    let missing = fixture
        .scheduler
        .replace_and_set_enabled(fixture.spec("python"), true, &[(name("nobody"), false)])
        .await;
    assert!(
        matches!(missing, Err(CronError::NotFound(_))),
        "{missing:?}"
    );
    assert_eq!(fixture.row(&replaced).await, replaced, "nothing changed");
}

/// The async forms tell this scheduler's worker at once: a row disabled by
/// `set_enabled_many_async` stops firing (REQ-CRON-0014, REQ-CRON-0017).
#[tokio::test]
async fn set_enabled_many_async_stops_the_next_tick() {
    let fixture = Fixture::new().await;
    let job = Arc::new(ScriptedJob::new());
    let schedule = fixture.start(fixture.spec("live")).await;
    let worker = fixture.worker(rust(&job)).await;
    fixture.step(60).await;
    job.wait_runs(1).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    fixture
        .scheduler
        .set_enabled_many(&vec![(schedule.spec.name.clone(), false)])
        .await
        .expect("disable");
    fixture.step(180).await;
    shutdown(worker, &fixture.clock).await;
    assert_eq!(job.runs(), 1);
    let replaced = fixture
        .scheduler
        .replace_and_set_enabled(fixture.spec("live"), false, &[])
        .await
        .expect("replace");
    assert!(!replaced.enabled);
}
