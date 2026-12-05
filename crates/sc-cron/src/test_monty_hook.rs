//! Monty hooks through the worker and `run_due`. Time is a manual clock.
//! The interpreter runs on the blocking pool in real time. A test waits on a
//! store write or on the scheduler's Monty feed watch, bounded by
//! [`common::WAIT`].

#![cfg(test)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use common::{Fixture, Write, idle_job, shutdown};
use sc_cron::{
    Clock, HookTarget, Job, RunOutcome, Schedule, ScheduleSpec, ScheduleStore, StopDecision,
};
use serde_json::{Value, json};

const FAST: &str = r#"
def cron_stop(hook):
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    return None
"#;

const STATE: &str = r#"
n = 0

def cron_stop(hook):
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    global n
    n = n + 1
    if n == 2:
        raise RuntimeError("seen 2")
    return None
"#;

const JSON_HOOK: &str = r#"
def cron_stop(hook):
    check(hook, "cron.stop")
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    check(hook, "cron.tick")
    return None

def check(hook, event):
    if hook["protocol"] != "sc-cron.hook.v1":
        raise ValueError("protocol")
    if hook["event"] != event:
        raise ValueError("event")
    if hook["schedule"] != "sync":
        raise ValueError("schedule")
    payload = hook["payload"]
    if payload["scope"] != "a":
        raise ValueError("scope")
    if payload["n"][0] != 1:
        raise ValueError("n")
    if hook["deadline"] == "":
        raise ValueError("deadline")
    if "beads" in hook or "team" in hook or "phase" in hook or "atm" in hook:
        raise ValueError("extra")
"#;

/// Native host call held until the test releases its condition variable.
const HOLD_STOP: &str = r#"
def cron_stop(hook):
    hold_stop()
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    raise RuntimeError("old-tick")
"#;

const NEW_SOURCE: &str = r#"
def cron_stop(hook):
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    raise RuntimeError("new-source")
"#;

const DISABLE: &str = r#"
n = 0

def cron_stop(hook):
    global n
    n = n + 1
    if n != 1:
        raise RuntimeError("repl survived")
    return {"action": "disable", "reason": "bye"}

def cron_tick(hook):
    raise RuntimeError("tick")
"#;

const BAD_ACTION: &str = r#"
def cron_stop(hook):
    return {"action": "nope", "reason": "x"}

def cron_tick(hook):
    raise RuntimeError("tick-ran")
"#;

const CONTROLLED_EXPIRY: &str = r#"
n = 0

def cron_stop(hook):
    global n
    n = n + 1
    if n > 1:
        raise RuntimeError("repl kept")
    expire()
    return {"action": "continue", "reason": "ok"}

def cron_tick(hook):
    return None
"#;

const RAISES: &str = r#"
n = 0

def cron_stop(hook):
    global n
    n = n + 1
    if n > 1:
        raise RuntimeError("repl kept")
    raise RuntimeError("boom")

def cron_tick(hook):
    return None
"#;

const SYNTAX: &str = "def (\n";

const MISSING_FN: &str = r#"
def cron_tick(hook):
    return None
"#;

#[derive(Default)]
struct HoldState {
    entered: tokio::sync::Notify,
    released: std::sync::Mutex<bool>,
    ready: std::sync::Condvar,
    expiration_entered: tokio::sync::Notify,
    expiration_released: std::sync::Mutex<bool>,
    expiration_ready: std::sync::Condvar,
    expirations: std::sync::atomic::AtomicUsize,
}
struct HoldHandshake(Arc<HoldState>);
impl HoldHandshake {
    fn new() -> Self {
        Self(Arc::default())
    }
    fn fixture(&self) -> Fixture {
        self.fixture_with_result(Ok(Value::Null))
    }
    fn failing_fixture(&self) -> Fixture {
        self.fixture_with_result(Err(sc_cron::CronError::HookFailed("held-stop".into())))
    }
    fn fixture_with_result(&self, result: Result<Value, sc_cron::CronError>) -> Fixture {
        let mut fixture = Fixture::new();
        let state = Arc::clone(&self.0);
        let expiration_state = Arc::clone(&self.0);
        let expiration_clock = Arc::clone(&fixture.clock);
        let hosts = sc_cron::MontyHostRegistry::new()
            .register("hold_stop", move |_: &sc_cron::MontyHostCall| {
                state.entered.notify_one();
                let released = state.released.lock().unwrap();
                let (released, _) = state
                    .ready
                    .wait_timeout_while(released, common::WAIT, |released| !*released)
                    .unwrap();
                assert!(*released, "held callback hang guard: release not signalled");
                drop(released);
                result.clone()
            })
            .expect("host registry")
            .register("expire", move |_: &sc_cron::MontyHostCall| {
                expiration_state.expiration_entered.notify_one();
                let released = expiration_state.expiration_released.lock().unwrap();
                let (released, _) = expiration_state
                    .expiration_ready
                    .wait_timeout_while(released, common::WAIT, |released| !*released)
                    .unwrap();
                assert!(
                    *released,
                    "expiration callback hang guard: release not signalled"
                );
                drop(released);
                expiration_state
                    .expirations
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                expiration_clock.advance_monotonic_for_test(
                    chrono::Duration::from_std(common::WAIT).expect("hang guard duration"),
                );
                Ok(Value::Null)
            })
            .expect("expiration host");
        fixture.scheduler = fixture.scheduler.with_monty_hosts(hosts);
        fixture
    }
    fn payload(&self) -> Value {
        json!({"scope":"a", "n":[1,2]})
    }
    async fn wait_entered(&self) {
        tokio::time::timeout(common::WAIT, self.0.entered.notified())
            .await
            .expect("host entered");
    }
    fn release_stop(&self) {
        *self.0.released.lock().unwrap() = true;
        self.0.ready.notify_all();
    }
    async fn wait_expiration_entered(&self) {
        tokio::time::timeout(common::WAIT, self.0.expiration_entered.notified())
            .await
            .expect("expiration host entry hang guard");
    }
    fn release_expiration(&self) {
        *self.0.expiration_released.lock().unwrap() = true;
        self.0.expiration_ready.notify_all();
    }
}

fn expiration_fixture() -> (Fixture, Arc<std::sync::atomic::AtomicUsize>) {
    let mut fixture = Fixture::new();
    let clock = Arc::clone(&fixture.clock);
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let hosts = sc_cron::MontyHostRegistry::new()
        .register("expire", move |_: &sc_cron::MontyHostCall| {
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            clock.advance_monotonic_for_test(
                chrono::Duration::from_std(common::WAIT).expect("hang guard duration"),
            );
            Ok(Value::Null)
        })
        .expect("expiration host");
    fixture.scheduler = fixture.scheduler.with_monty_hosts(hosts);
    (fixture, calls)
}
impl Drop for HoldHandshake {
    fn drop(&mut self) {
        self.release_stop();
        self.release_expiration();
    }
}

fn spec(name: &str, source: &str, timeout: Duration) -> ScheduleSpec {
    spec_with_payload(name, source, timeout, json!({"scope": "a", "n": [1, 2]}))
}

fn spec_with_payload(
    name: &str,
    source: &str,
    timeout: Duration,
    payload: serde_json::Value,
) -> ScheduleSpec {
    ScheduleSpec::with_hook(
        name,
        "0 * * * * *",
        timeout,
        payload,
        HookTarget::monty(source).expect("source"),
    )
    .expect("spec")
}

fn hold_stop_spec(name: &str, handshake: &HoldHandshake, timeout: Duration) -> ScheduleSpec {
    spec_with_payload(name, HOLD_STOP, timeout, handshake.payload())
}

fn count_runs(writes: &[Write], schedule: &Schedule, needle: Option<&str>) -> usize {
    writes
        .iter()
        .filter(|write| match write {
            Write::Run {
                id,
                outcome: why @ RunOutcome::Failed { .. },
                changed: true,
            } if *id == schedule.id => needle.is_none_or(|needle| {
                why.to_string()
                    .strip_prefix("failed: ")
                    .expect("failed detail")
                    .contains(needle)
            }),
            Write::Run {
                id, changed: true, ..
            } if *id == schedule.id && needle.is_none() => true,
            Write::Run {
                id,
                outcome: RunOutcome::TimedOut,
                changed: true,
            } if *id == schedule.id && needle == Some("timed_out") => true,
            _ => false,
        })
        .count()
}

async fn wait_run_count(
    fixture: &Fixture,
    schedule: &Schedule,
    needle: Option<&str>,
    count: usize,
) {
    fixture
        .store
        .wait_writes(&format!("{count} runs ({needle:?})"), |writes| {
            count_runs(writes, schedule, needle) >= count
        })
        .await;
}

async fn wait_monty_feed_at_least(feeds: &mut tokio::sync::watch::Receiver<usize>, level: usize) {
    let reached = tokio::time::timeout(common::WAIT, feeds.wait_for(|count| *count >= level))
        .await
        .is_ok_and(|ready| ready.is_ok());
    let seen = *feeds.borrow();
    assert!(
        reached,
        "timed out waiting for monty feed level >={level}; saw {seen}"
    );
}

async fn wait_feeds_settled(feeds: &mut tokio::sync::watch::Receiver<usize>) {
    let settled = tokio::time::timeout(common::WAIT, feeds.wait_for(|level| *level == 0))
        .await
        .is_ok_and(|ready| ready.is_ok());
    let level = *feeds.borrow();
    assert!(
        settled,
        "timed out waiting for monty feeds to finish; still {level}"
    );
}

async fn wait_launch_stored(fixture: &Fixture, schedule: &Schedule, before: usize) {
    let id = schedule.id;
    fixture
        .store
        .wait_writes("next run stored for launch", move |writes| {
            writes.iter().skip(before).any(|write| {
                matches!(write, Write::Next { id: written, changed: true } if *written == id)
            })
        })
        .await;
}

fn runs_containing(fixture: &Fixture, schedule: &Schedule, needle: &str) -> usize {
    fixture
        .store
        .writes()
        .iter()
        .filter(|write| {
            matches!(write, Write::Run { id, outcome: why @ RunOutcome::Failed { .. }, changed: true }
                if *id == schedule.id && why.to_string().strip_prefix("failed: ").expect("failed detail").contains(needle))
        })
        .count()
}

async fn wait_failed(fixture: &Fixture, schedule: &Schedule, needle: &str) {
    let id = schedule.id;
    let needle = needle.to_owned();
    fixture
        .store
        .wait_write("failed run", move |write| {
            matches!(write, Write::Run { id: written, outcome: why @ RunOutcome::Failed { .. }, changed: true }
                if *written == id && why.to_string().strip_prefix("failed: ").expect("failed detail").contains(&needle))
        })
        .await;
}

struct Hang(Arc<tokio::sync::Notify>);

#[async_trait]
impl Job for Hang {
    async fn run(&self, _payload: &Value, _deadline: Instant) -> RunOutcome {
        self.0.notify_one();
        std::future::pending().await
    }

    async fn should_stop(&self, _payload: &Value) -> StopDecision {
        StopDecision::Continue
    }
}

#[tokio::test]
async fn state_survives_ticks_of_the_same_generation() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", STATE, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    fixture.step(60).await;
    wait_failed(&fixture, &schedule, "seen 2").await;
    shutdown(worker).await;
}

#[tokio::test]
async fn the_hook_object_matches_the_protocol() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", JSON_HOOK, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    fixture.store.wait_recorded(&schedule, RunOutcome::Ok).await;
    shutdown(worker).await;
}

#[tokio::test]
async fn a_replace_during_stop_compiles_the_new_source_on_the_next_run() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.fixture();
    let schedule = fixture.start(hold_stop_spec("sync", &handshake, common::WAIT));
    let mut feeds = fixture.scheduler.subscribe_monty_feeds();
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    wait_monty_feed_at_least(&mut feeds, 1).await;
    let replaced = fixture
        .scheduler
        .replace_and_set_enabled_async(spec("sync", NEW_SOURCE, common::WAIT), true, Vec::new())
        .await
        .expect("replace");
    handshake.release_stop();
    fixture.step(60).await;
    wait_failed(&fixture, &replaced, "new-source").await;
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "old-tick"), 0);
}

#[tokio::test]
async fn an_external_delete_during_stop_skips_the_tick_and_writes_no_outcome() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.fixture();
    let schedule = fixture.start(hold_stop_spec("sync", &handshake, common::WAIT));
    let mut feeds = fixture.scheduler.subscribe_monty_feeds();
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    wait_monty_feed_at_least(&mut feeds, 1).await;
    fixture
        .scheduler
        .stop_async(schedule.id, schedule.generation, "gone")
        .await
        .expect("stop");
    handshake.release_stop();
    wait_feeds_settled(&mut feeds).await;
    shutdown(worker).await;
    let row = fixture.row(&schedule);
    assert!(row.last_outcome.is_none(), "{:?}", row.last_outcome);
    assert!(!row.is_active());
    assert_eq!(runs_containing(&fixture, &schedule, "old-tick"), 0);
}

#[tokio::test]
async fn an_external_disable_during_stop_skips_the_tick() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.fixture();
    let schedule = fixture.start(hold_stop_spec("sync", &handshake, common::WAIT));
    let mut feeds = fixture.scheduler.subscribe_monty_feeds();
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    wait_monty_feed_at_least(&mut feeds, 1).await;
    fixture
        .scheduler
        .set_enabled_async(&schedule.spec.name, false)
        .await
        .expect("disable");
    handshake.release_stop();
    wait_feeds_settled(&mut feeds).await;
    shutdown(worker).await;
    let row = fixture.row(&schedule);
    assert!(row.last_outcome.is_none(), "{:?}", row.last_outcome);
    assert!(!row.enabled);
    assert_eq!(runs_containing(&fixture, &schedule, "old-tick"), 0);
}

#[tokio::test]
async fn shutdown_during_continue_leaves_the_outcome_unchanged() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.fixture();
    let schedule = fixture.start(hold_stop_spec("sync", &handshake, common::WAIT));
    let mut feeds = fixture.scheduler.subscribe_monty_feeds();
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    wait_monty_feed_at_least(&mut feeds, 1).await;
    let shutdown = worker.shutdown(tokio::time::Instant::now() + common::WAIT);
    tokio::pin!(shutdown);
    let first = std::future::poll_fn(|context| {
        std::task::Poll::Ready(std::future::Future::poll(shutdown.as_mut(), context))
    })
    .await;
    assert!(first.is_pending(), "held host keeps shutdown pending");
    handshake.release_stop();
    let stopped = tokio::time::timeout(common::WAIT, shutdown)
        .await
        .expect("shutdown completion hang guard");
    assert!(stopped, "the hold finished before the deadline");
    let row = fixture.row(&schedule);
    assert!(row.last_outcome.is_none(), "{:?}", row.last_outcome);
    assert_eq!(runs_containing(&fixture, &schedule, "old-tick"), 0);
}

#[tokio::test]
async fn a_handle_deadline_aborts_rust_siblings_and_waits_for_monty() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.failing_fixture();
    let quick = fixture.start(spec("quick", FAST, common::WAIT));
    let slow = fixture.start(hold_stop_spec("slow", &handshake, common::WAIT));
    let rust = fixture.start(fixture.spec("rust"));
    let rust_entered = Arc::new(tokio::sync::Notify::new());
    let worker = fixture
        .worker(Arc::new(Hang(Arc::clone(&rust_entered))))
        .await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    tokio::time::timeout(common::WAIT, rust_entered.notified())
        .await
        .expect("rust start hang guard");
    fixture.store.wait_recorded(&quick, RunOutcome::Ok).await;
    let handle = tokio::spawn(async move { worker.shutdown(tokio::time::Instant::now()).await });
    assert!(
        tokio::time::timeout(
            common::WAIT,
            fixture.scheduler.wait_monty_shutdown_deadlines(0)
        )
        .await
        .unwrap_or_else(|_| panic!(
            "shutdown cutoff hang guard; slow={:?}, rust={:?}",
            fixture.row(&slow).last_outcome,
            fixture.row(&rust).last_outcome
        ))
    );
    fixture
        .store
        .wait_recorded(&rust, RunOutcome::TimedOut)
        .await;
    assert!(
        fixture.row(&slow).last_outcome.is_none(),
        "monty is not timed out at the handle deadline: {:?}",
        fixture.row(&slow).last_outcome
    );
    assert_eq!(
        fixture.row(&rust).last_outcome,
        Some(RunOutcome::TimedOut),
        "the rust sibling is aborted"
    );
    handshake.release_stop();
    let stopped = tokio::time::timeout(common::WAIT, handle)
        .await
        .expect("shutdown join hang guard")
        .expect("shutdown task");
    assert!(!stopped, "shutdown waits out the monty feed");
    assert!(
        matches!(fixture.row(&slow).last_outcome, Some(ref detail @ RunOutcome::Failed { .. }) if detail.to_string().strip_prefix("failed: ").expect("failed detail").contains("held-stop"))
    );
    assert_eq!(runs_containing(&fixture, &slow, "repl kept"), 0);
}

#[tokio::test]
async fn two_monty_feeds_and_one_rust_run_at_handle_deadline() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.failing_fixture();
    let monty_short = fixture.start(spec("monty-short", CONTROLLED_EXPIRY, common::WAIT));
    let monty_long = fixture.start(hold_stop_spec("monty-long", &handshake, common::WAIT));
    let rust = fixture.start(
        ScheduleSpec::new("rust", "0 * * * * *", common::WAIT * 2, json!({})).expect("rust spec"),
    );
    let rust_entered = Arc::new(tokio::sync::Notify::new());
    let worker = fixture
        .worker(Arc::new(Hang(Arc::clone(&rust_entered))))
        .await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    handshake.wait_expiration_entered().await;
    tokio::time::timeout(common::WAIT, rust_entered.notified())
        .await
        .expect("rust start hang guard");
    handshake.release_expiration();
    fixture
        .store
        .wait_recorded(&monty_short, RunOutcome::TimedOut)
        .await;
    assert_eq!(
        handshake
            .0
            .expirations
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert!(
        fixture.row(&monty_long).last_outcome.is_none(),
        "second monty feed still running: {:?}",
        fixture.row(&monty_long).last_outcome
    );
    let handle = tokio::spawn(async move { worker.shutdown(tokio::time::Instant::now()).await });
    assert!(
        tokio::time::timeout(
            common::WAIT,
            fixture.scheduler.wait_monty_shutdown_deadlines(0)
        )
        .await
        .unwrap_or_else(|_| panic!(
            "shutdown cutoff hang guard; monty={:?}, rust={:?}",
            fixture.row(&monty_long).last_outcome,
            fixture.row(&rust).last_outcome
        ))
    );
    fixture
        .store
        .wait_recorded(&rust, RunOutcome::TimedOut)
        .await;
    assert!(
        fixture.row(&monty_long).last_outcome.is_none(),
        "handle deadline must not time out the second monty feed early: {:?}",
        fixture.row(&monty_long).last_outcome
    );
    assert_eq!(
        fixture.row(&rust).last_outcome,
        Some(RunOutcome::TimedOut),
        "rust sibling aborted at handle deadline"
    );
    handshake.release_stop();
    let stopped = tokio::time::timeout(common::WAIT, handle)
        .await
        .expect("shutdown join hang guard")
        .expect("shutdown task");
    assert!(!stopped, "worker waits out remaining monty feeds");
    assert!(
        matches!(fixture.row(&monty_long).last_outcome, Some(ref detail @ RunOutcome::Failed { .. }) if detail.to_string().strip_prefix("failed: ").expect("failed detail").contains("held-stop"))
    );
}

#[tokio::test]
async fn a_monty_only_shutdown_does_not_time_out_until_the_feed_returns() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.failing_fixture();
    let schedule = fixture.start(hold_stop_spec("slow", &handshake, common::WAIT));
    let feeds = fixture.scheduler.subscribe_monty_feeds();
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    handshake.wait_entered().await;
    assert!(
        *feeds.borrow() >= 1,
        "monty feed did not start before shutdown"
    );
    let handle = tokio::spawn(async move { worker.shutdown(tokio::time::Instant::now()).await });
    let heard = tokio::time::timeout(
        common::WAIT,
        fixture.scheduler.wait_monty_shutdown_deadlines(0),
    )
    .await;
    assert!(
        matches!(heard, Ok(true)),
        "shutdown deadline was not observed"
    );
    assert!(fixture.row(&schedule).last_outcome.is_none());
    assert!(
        *feeds.borrow() >= 1,
        "monty feed ended at the shutdown deadline"
    );
    handshake.release_stop();
    let stopped = tokio::time::timeout(common::WAIT, handle)
        .await
        .expect("shutdown join hang guard")
        .expect("shutdown task");
    assert!(!stopped);
    assert!(
        matches!(fixture.row(&schedule).last_outcome, Some(ref detail @ RunOutcome::Failed { .. }) if detail.to_string().strip_prefix("failed: ").expect("failed detail").contains("held-stop"))
    );
}

#[tokio::test]
async fn dropping_run_due_does_not_abort_the_feed_or_start_a_second_one() {
    let handshake = HoldHandshake::new();
    let fixture = handshake.fixture();
    let schedule = fixture.start(hold_stop_spec("sync", &handshake, common::WAIT));
    fixture.clock.advance(chrono::Duration::seconds(60));
    let before = fixture.store.writes().len();
    let scheduler = fixture.scheduler.share();
    let running = tokio::spawn(async move { scheduler.run_due(idle_job()).await });
    wait_launch_stored(&fixture, &schedule, before).await;
    handshake.wait_entered().await;
    let due = fixture.clock.now();
    fixture
        .store
        .set_next(
            schedule.id,
            schedule.generation,
            sc_cron::Timestamp::from_datetime(due),
        )
        .expect("put the row back to due");
    let second = tokio::time::timeout(common::WAIT, fixture.scheduler.run_due(idle_job()))
        .await
        .expect("second run hang guard")
        .expect("second");
    assert!(
        second.is_empty(),
        "the name is already in a feed: {second:?}"
    );
    // Do not step the manual clock: that moves the monotonic deadline the
    // in-flight feed already captured. The worker still sees the row as due.
    let worker = fixture.worker(idle_job()).await;
    running.abort();
    assert!(
        tokio::time::timeout(common::WAIT, running)
            .await
            .expect("cancel join hang guard")
            .expect_err("caller cancelled")
            .is_cancelled()
    );
    handshake.release_stop();
    wait_failed(&fixture, &schedule, "old-tick").await;
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "old-tick"), 1);
}

#[tokio::test]
async fn an_awaited_run_due_records_timed_out_only_after_the_feed_returns() {
    let handshake = HoldHandshake::new();
    let held = handshake.fixture();
    let gated = held.start(hold_stop_spec("held", &handshake, common::WAIT));
    held.clock.advance(chrono::Duration::seconds(60));
    let scheduler = held.scheduler.share();
    let running = tokio::spawn(async move { scheduler.run_due(idle_job()).await });
    handshake.wait_entered().await;
    assert!(held.row(&gated).last_outcome.is_none());
    handshake.release_stop();
    let done = tokio::time::timeout(common::WAIT, running)
        .await
        .expect("gated join hang guard")
        .expect("gated join")
        .expect("gated due");
    assert_eq!(done.len(), 1);
    assert_eq!(held.row(&gated).last_outcome, Some(done[0].outcome.clone()));
    assert!(
        matches!(done[0].outcome, ref detail @ RunOutcome::Failed { .. } if detail.to_string().strip_prefix("failed: ").expect("failed detail").contains("old-tick"))
    );
    let (fixture, expirations) = expiration_fixture();
    let schedule = fixture.start(spec("slow", CONTROLLED_EXPIRY, common::WAIT));
    fixture.clock.advance(chrono::Duration::seconds(60));
    let before = fixture.store.writes().len();
    let scheduler = fixture.scheduler.share();
    let id = schedule.id;
    let running = tokio::spawn(async move { scheduler.run_due(idle_job()).await });
    wait_launch_stored(&fixture, &schedule, before).await;
    let done = tokio::time::timeout(common::WAIT, running)
        .await
        .expect("run_due hang guard")
        .expect("join")
        .expect("run_due");
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].outcome, RunOutcome::TimedOut);
    assert_eq!(expirations.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        fixture.row(&schedule).last_outcome,
        Some(RunOutcome::TimedOut)
    );
    let _ = id;
}

#[tokio::test]
async fn a_disable_answer_skips_the_tick_and_drops_the_repl() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", DISABLE, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    fixture.store.wait_disabled(&schedule, "bye").await;
    fixture
        .scheduler
        .set_enabled_async(&schedule.spec.name, true)
        .await
        .expect("enable");
    fixture.step(60).await;
    let id = schedule.id;
    fixture
        .store
        .wait_writes("second disable", move |writes| {
            writes
                .iter()
                .filter(|write| {
                    matches!(write, Write::Disable { id: written, reason, changed: true }
                        if *written == id && reason == "bye")
                })
                .count()
                >= 2
        })
        .await;
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "tick"), 0);
    assert_eq!(runs_containing(&fixture, &schedule, "repl survived"), 0);
}

#[tokio::test]
async fn a_stop_answer_other_than_continue_disable_or_delete_fails_without_a_tick() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", BAD_ACTION, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    // Unknown provider values are redacted by the shared Python/Monty reply parser.
    wait_failed(
        &fixture,
        &schedule,
        "unknown action; expected continue, disable or delete",
    )
    .await;
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "nope"), 0);
    assert_eq!(runs_containing(&fixture, &schedule, "tick-ran"), 0);
}

#[tokio::test]
async fn a_feed_time_limit_drops_the_repl_so_the_next_tick_compiles_again() {
    let (fixture, expirations) = expiration_fixture();
    let schedule = fixture.start(spec("sync", CONTROLLED_EXPIRY, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    fixture
        .store
        .wait_recorded(&schedule, RunOutcome::TimedOut)
        .await;
    fixture.step(60).await;
    wait_run_count(&fixture, &schedule, Some("timed_out"), 2).await;
    assert_eq!(expirations.load(std::sync::atomic::Ordering::SeqCst), 2);
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "repl kept"), 0);
}

#[tokio::test]
async fn a_raising_hook_drops_the_repl_so_the_next_tick_compiles_again() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", RAISES, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    wait_failed(&fixture, &schedule, "boom").await;
    fixture.step(60).await;
    wait_run_count(&fixture, &schedule, Some("boom"), 2).await;
    shutdown(worker).await;
    assert_eq!(runs_containing(&fixture, &schedule, "repl kept"), 0);
}

#[tokio::test]
async fn source_that_does_not_compile_is_hook_failed() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", SYNTAX, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    wait_failed(&fixture, &schedule, "HOOK_FAILED").await;
    shutdown(worker).await;
}

#[tokio::test]
async fn source_missing_a_hook_function_is_hook_failed() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", MISSING_FN, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    wait_failed(&fixture, &schedule, "HOOK_FAILED").await;
    shutdown(worker).await;
}

#[tokio::test]
async fn a_failing_feed_still_lets_shutdown_finish() {
    let fixture = Fixture::new();
    let schedule = fixture.start(spec("sync", RAISES, common::WAIT));
    let worker = fixture.worker(idle_job()).await;
    fixture.step(60).await;
    wait_failed(&fixture, &schedule, "boom").await;
    let stopped = tokio::time::timeout(
        common::WAIT,
        worker.shutdown(tokio::time::Instant::now() + common::WAIT),
    )
    .await
    .expect("shutdown hang guard");
    assert!(stopped);
}

#[tokio::test]
async fn monty_stop_projection_preserves_legacy_ignored_values() {
    for (reply, valid) in [
        ("{'action':'continue','reason':17}", true),
        ("{'action':'continue','reason':''}", true),
        ("{'action':'continue','reason':False}", true),
        ("{'action':'continue','reason':None}", true),
        ("{'action':'continue','reason':'ok'}", true),
        ("{'action':'continue',1:'ignored'}", true),
        ("{'action':'continue','extra':(1,2)}", true),
        ("{'action':'disable','reason':17}", false),
        ("{'action':'delete','reason':''}", false),
    ] {
        let fixture = Fixture::new();
        let source = format!(
            "def cron_stop(hook):\n    return {reply}\ndef cron_tick(hook):\n    return None\n"
        );
        fixture.start(spec("reason", &source, common::WAIT));
        fixture.clock.advance(chrono::Duration::seconds(60));
        let runs = tokio::time::timeout(common::WAIT, fixture.scheduler.run_due(idle_job()))
            .await
            .expect("run due hang guard")
            .expect("run due");
        assert_eq!(runs.len(), 1);
        if valid {
            assert_eq!(runs[0].outcome, RunOutcome::Ok);
        } else {
            assert_eq!(
                runs[0].outcome.failure_parts().and_then(|parts| parts.code),
                Some("HOST_REPLY")
            );
        }
    }
}

#[tokio::test]
async fn registered_host_handshake_preserves_release_before_entry() {
    let handshake = HoldHandshake::new();
    handshake.release_stop();
    let fixture = handshake.fixture();
    fixture.start(hold_stop_spec("released", &handshake, common::WAIT));
    fixture.clock.advance(chrono::Duration::seconds(60));
    let runs = tokio::time::timeout(common::FAILURE_GUARD, fixture.scheduler.run_due(idle_job()))
        .await
        .expect("run due hang guard")
        .expect("run due");
    handshake.wait_entered().await;
    assert_eq!(runs.len(), 1);
    assert!(
        matches!(runs[0].outcome, ref detail @ RunOutcome::Failed { .. } if detail.to_string().strip_prefix("failed: ").expect("failed detail").contains("old-tick")),
        "the released stop continued into tick"
    );
}
