//! The Python hook runner through the public API, with a stub module in place
//! of a real hook and a manual clock in place of time. `python3` runs the
//! stub, so these tests run on Unix; the Windows job-object path is checked
//! by compiling it.
//!
//! No test measures real time. Kill tests wait for the real child's readiness
//! signal before advancing the injected manual clock.

#![cfg(unix)]
#![expect(
    clippy::expect_used,
    reason = "test code: a failed expectation is the test failure"
)]

mod common;

use std::time::Duration;

use common::{Fixture, Stub, at, name, read_pipe, shutdown, wait_pipe};
use sc_cron::{
    Clock, CronError, HookCall, HookEvent, HookStatus, MAX_HOOK_OUTPUT_BYTES, ManualClock,
    PythonHook, RunOutcome, RunTimeout,
};
use serde_json::{Value, json};

fn call<'a>(
    clock: &ManualClock,
    schedule: &'a sc_cron::ScheduleName,
    payload: &'a Value,
    timeout_secs: u64,
    left_secs: u64,
) -> HookCall<'a> {
    HookCall {
        event: HookEvent::Tick,
        schedule,
        payload,
        timeout: RunTimeout::new(Duration::from_secs(timeout_secs)).expect("timeout"),
        deadline: clock.monotonic_now() + Duration::from_secs(left_secs),
    }
}

#[tokio::test]
async fn a_python_hook_runs_isolated_from_a_temp_dir_with_one_json_object() {
    let stub = Stub::new();
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let schedule = name("sync");
    let payload = json!({"scope": "a", "n": [1, 2]});
    let output = stub
        .hook("hook.py")
        .invoke(&clock, &call(&clock, &schedule, &payload, 20, 20))
        .await
        .expect("invoke");
    assert!(matches!(output.status, HookStatus::Exited(status) if status.success()));

    let calls = stub.calls();
    assert_eq!(calls.len(), 1);
    let recorded = &calls[0];
    // `python3 <module> cron.tick`.
    assert_eq!(recorded.argv.len(), 2, "{:?}", recorded.argv);
    assert!(recorded.argv[0].ends_with("hook.py"), "{:?}", recorded.argv);
    assert_eq!(recorded.argv[1], "cron.tick");
    // One JSON object on stdin; the deadline is the run's, as a UTC instant.
    let stdin: Value = serde_json::from_str(&recorded.stdin).expect("stdin is JSON");
    assert_eq!(stdin["schedule"], "sync");
    assert_eq!(stdin["payload"], json!({"scope": "a", "n": [1, 2]}));
    assert!(stdin.get("team").is_none());
    assert!(stdin.get("phase").is_none());
    assert_eq!(
        stdin,
        json!({
            "protocol": "sc-cron.hook.v1",
            "event": "cron.tick",
            "schedule": "sync",
            "payload": {"scope": "a", "n": [1, 2]},
            "deadline": "2026-10-25T00:00:20.000000Z",
        })
    );
    // A fresh temporary directory, not the caller's, and gone afterwards.
    let here = std::env::current_dir().expect("cwd");
    assert_ne!(recorded.cwd, here.canonicalize().expect("canonical cwd"));
    assert!(
        !recorded
            .cwd
            .starts_with(stub.dir().canonicalize().expect("stub dir"))
    );
    assert!(
        recorded
            .cwd
            .file_name()
            .is_some_and(|dir| dir.to_string_lossy().starts_with("sc-cron-child-"))
    );
    assert!(!recorded.cwd.exists(), "the temporary directory is removed");
}

#[tokio::test]
async fn the_event_name_is_cron_stop_for_the_stop_check() {
    let stub = Stub::new();
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let (schedule, payload) = (name("sync"), json!({}));
    let mut stop = call(&clock, &schedule, &payload, 20, 20);
    stop.event = HookEvent::Stop;
    stub.hook("m").invoke(&clock, &stop).await.expect("invoke");
    let stdin: Value = serde_json::from_str(&stub.calls()[0].stdin).expect("json");
    assert_eq!(stdin["event"], "cron.stop");
}

/// A hook killed at its timeout, or at the time left before the run's
/// deadline when that is sooner. The real interpreter signals readiness;
/// only the controlled clock advance can end the hanging hook.
#[tokio::test]
async fn a_hook_is_killed_at_the_timeout_capped_by_the_deadline() {
    let (schedule, payload) = (name("sync"), json!({}));
    // (row timeout, time left before the run's deadline, expected kill time), in seconds.
    for (timeout, left, killed_at) in [(3600, 5, 5), (7, 3600, 7), (9, 9, 9)] {
        let stub = Stub::new();
        stub.mode("tick", "hang");
        let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
        let ready = read_pipe(stub.fifo("ready"));
        let hook = stub.hook("m");
        let input = call(&clock, &schedule, &payload, timeout, left);
        let run = hook.invoke(&clock, &input);
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("hook exited before readiness: {result:?}"),
            _ = wait_pipe(ready, "hanging Python hook readiness") => {}
        }
        clock.wait_parks_above(0).await;
        let started = clock.monotonic_now();
        clock.advance(chrono::Duration::seconds(killed_at));
        let output = tokio::time::timeout(common::FAILURE_GUARD, run)
            .await
            .expect("hook did not exit after controlled expiry")
            .expect("invoke");
        assert_eq!(output.status, HookStatus::TimedOut, "{timeout}/{left}");
        assert_eq!(
            clock.monotonic_now().duration_since(started),
            Duration::from_secs(killed_at as u64),
            "timeout {timeout} s, {left} s left"
        );
    }
}

/// Nothing is started once the deadline has passed, not even the interpreter:
/// one that does not exist would otherwise be a start failure.
#[tokio::test]
async fn a_hook_whose_deadline_has_passed_is_not_started() {
    let stub = Stub::new();
    let missing = PythonHook::new(stub.module())
        .expect("hook")
        .with_program(stub.dir().join("no-such-python"));
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let (schedule, payload) = (name("sync"), json!({}));
    let due = call(&clock, &schedule, &payload, 20, 10);
    clock.advance(chrono::Duration::seconds(10));
    let output = missing.invoke(&clock, &due).await.expect("not started");
    assert_eq!(output.status, HookStatus::TimedOut);
    // The same through the stub: no call was recorded.
    let output = stub.hook("m").invoke(&clock, &due).await.expect("invoke");
    assert_eq!(output.status, HookStatus::TimedOut);
    assert!(stub.calls().is_empty(), "nothing was started");
}

#[tokio::test]
async fn output_is_capped_and_a_flooding_hook_is_not_blocked() {
    let stub = Stub::new();
    stub.mode("tick", "flood");
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let (schedule, payload) = (name("sync"), json!({}));
    let output = stub
        .hook("m")
        .invoke(&clock, &call(&clock, &schedule, &payload, 20, 20))
        .await
        .expect("invoke");
    assert!(matches!(output.status, HookStatus::Exited(status) if status.success()));
    assert_eq!(output.stdout.len(), MAX_HOOK_OUTPUT_BYTES);
    assert_eq!(output.stderr.len(), MAX_HOOK_OUTPUT_BYTES);
    assert!(output.stdout.bytes().all(|byte| byte == b'x'));
    assert!(output.stderr.bytes().all(|byte| byte == b'y'));
    assert!(output.stdout_truncated && output.stderr_truncated);
}

#[tokio::test]
async fn output_under_the_cap_is_kept_whole_and_not_flagged() {
    let stub = Stub::new();
    stub.reply("tick", "hello");
    stub.exit("tick", 3);
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let (schedule, payload) = (name("sync"), json!({}));
    let output = stub
        .hook("m")
        .invoke(&clock, &call(&clock, &schedule, &payload, 20, 20))
        .await
        .expect("invoke");
    assert_eq!(output.stdout, "hello");
    assert!(!output.stdout_truncated && !output.stderr_truncated);
    assert!(matches!(output.status, HookStatus::Exited(status) if status.code() == Some(3)));
}

#[tokio::test]
async fn an_interpreter_that_cannot_start_is_a_hook_failure() {
    let stub = Stub::new();
    let missing = PythonHook::new(stub.module())
        .expect("hook")
        .with_program(stub.dir().join("no-such-python"));
    let clock = ManualClock::new(at("2026-10-25T00:00:00Z"));
    let (schedule, payload) = (name("sync"), json!({}));
    let error = missing
        .invoke(&clock, &call(&clock, &schedule, &payload, 20, 20))
        .await
        .expect_err("cannot start");
    assert!(matches!(error, CronError::HookFailed(_)), "{error}");
    assert_eq!(error.code(), "HOOK_FAILED");
    assert!(error.to_string().contains("hook could not run"), "{error}");
}

/// The run's deadline kills the hook, and everything the hook started: the
/// worker aborts the run at the deadline on the manual clock, which drops the
/// supervisor, which kills the process group. The stub holds the write end of
/// a named pipe in the hook and in a grandchild; the pipe reaches its end only
/// when both are dead.
#[tokio::test]
async fn hanging_hook_is_killed() {
    let stub = Stub::new();
    stub.reply("stop", r#"{"action": "continue"}"#);
    stub.mode("tick", "fork");
    let (ready, life) = (stub.fifo("ready"), stub.fifo("life"));
    let (ready, life) = (read_pipe(ready), read_pipe(life));

    let fixture = Fixture::new().await;
    let schedule = fixture
        .start(fixture.python_spec("hang", stub.module()))
        .await;
    let worker = fixture.worker(common::idle_job()).await;
    fixture.step(60).await;
    wait_pipe(ready, "the hook to start its grandchild").await;

    // The run's deadline is 20 s after it launched.
    fixture.step(20).await;
    fixture
        .store
        .wait_recorded(&schedule, RunOutcome::TimedOut)
        .await;
    wait_pipe(life, "the hook and its grandchild to die").await;
    shutdown(worker, &fixture.clock).await;

    let row = fixture.row(&schedule).await;
    assert!(
        row.is_active() && row.enabled,
        "a timed-out run keeps the schedule"
    );
    // The stop check and the tick both ran, in that order.
    let events: Vec<String> = stub
        .calls()
        .iter()
        .map(|call| serde_json::from_str::<Value>(&call.stdin).expect("json")["event"].to_string())
        .collect();
    assert_eq!(events, [r#""cron.stop""#, r#""cron.tick""#]);
}

#[tokio::test]
async fn a_python_target_ticks_with_the_stop_check_first_and_one_deadline() {
    let stub = Stub::new();
    stub.reply("stop", r#"{"action": "continue", "reason": "go on"}"#);
    let fixture = Fixture::new().await;
    let schedule = fixture
        .start(fixture.python_spec("ticks", stub.module()))
        .await;
    let worker = fixture.worker(common::idle_job()).await;
    fixture.step(60).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    shutdown(worker, &fixture.clock).await;

    let calls = stub.calls();
    let stdin = |n: usize| serde_json::from_str::<Value>(&calls[n].stdin).expect("json");
    assert_eq!(calls.len(), 2);
    assert_eq!(stdin(0)["event"], "cron.stop");
    assert_eq!(stdin(1)["event"], "cron.tick");
    // Both hooks are given the run's deadline, 20 s after the launch at 00:01:00.
    assert_eq!(stdin(0)["deadline"], "2026-10-19T00:01:20.000000Z");
    assert_eq!(stdin(0)["deadline"], stdin(1)["deadline"]);
    assert_eq!(stdin(1)["schedule"], "ticks");
    assert_eq!(stdin(1)["payload"], schedule.spec.payload);
}

#[tokio::test]
async fn a_failing_tick_hook_is_recorded_failed_and_the_schedule_goes_on() {
    let stub = Stub::new();
    stub.reply("stop", r#"{"action": "continue"}"#);
    stub.exit("tick", 3);
    let fixture = Fixture::new().await;
    let schedule = fixture
        .start(fixture.python_spec("fails", stub.module()))
        .await;
    let worker = fixture.worker(common::idle_job()).await;
    fixture.step(60).await;
    fixture
        .store
        .wait_write("a failed run", |write| {
            matches!(write, common::Write::Run { outcome: why @ RunOutcome::Failed { .. }, changed: true, .. }
                if why.to_string().strip_prefix("failed: ").expect("failed detail").contains("exit status: 3"))
        })
        .await;
    shutdown(worker, &fixture.clock).await;
    assert!(fixture.row(&schedule).await.is_active());
}

#[tokio::test]
async fn a_python_row_in_the_first_release_schema_runs_with_empty_environment() {
    let stub = Stub::new();
    stub.reply("stop", r#"{"action": "continue", "reason": "ok"}"#);
    let root = tempfile::tempdir().expect("tempdir");
    let path = root.path().join("cron.db");
    let db = sc_runtime_db_sqlite::async_impl::SqliteDatabase::open(
        &path,
        sc_runtime_db_sqlite::SqliteOpenOptions::default(),
    )
    .await
    .expect("database");
    sc_storage::register_schema(&db, &sc_cron::schema_spec())
        .await
        .expect("schema");
    let store = std::sync::Arc::new(sc_cron::CronStorage::new(
        db,
        sc_cron::ScheduleLimits::default(),
    ));
    let clock = std::sync::Arc::new(sc_cron::ManualClock::new(at("2026-10-19T00:00:00Z")));
    let scheduler = sc_cron::Scheduler::new(
        store.clone(),
        clock.clone(),
        std::sync::Arc::new(sc_cron::SeqJitter::default()),
    );
    let spec = sc_cron::ScheduleSpec::with_hook(
        "stored-python",
        "0 * * * * *",
        Duration::from_secs(20),
        serde_json::json!({}),
        sc_cron::HookTarget::python(stub.module()).expect("target"),
    )
    .expect("spec");
    let row = scheduler.start(spec).await.expect("start");
    assert!(row.spec.environment.is_empty());
    clock.advance(chrono::Duration::seconds(60));
    let runs = scheduler.run_due(common::idle_job()).await.expect("due");
    assert_eq!(runs[0].outcome, RunOutcome::Ok);
    assert_eq!(
        store
            .get(row.id)
            .await
            .expect("get")
            .expect("row")
            .last_outcome,
        Some(RunOutcome::Ok)
    );
    assert_eq!(stub.calls().len(), 2, "stop and tick both ran");
}
