#![cfg(test)]
use super::*;
use sc_invoke::{Invoker, Invokers, JobKind};
#[path = "tests/memory.rs"]
mod memory;
use memory::MemoryStorage;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

#[test]
fn public_timestamp_is_jiff_timestamp() {
    fn takes_cron(value: crate::Timestamp) -> jiff::Timestamp {
        value
    }
    fn takes_jiff(value: jiff::Timestamp) -> crate::Timestamp {
        value
    }
    let value = jiff::Timestamp::UNIX_EPOCH;
    assert_eq!(takes_jiff(takes_cron(value)), value);
}

#[test]
fn log_levels_deserialize_from_lowercase_config() {
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"all\""),
        Ok(LogLevel::All)
    ));
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"errors\""),
        Ok(LogLevel::Errors)
    ));
    assert!(matches!(
        serde_json::from_str::<LogLevel>("\"off\""),
        Ok(LogLevel::Off)
    ));
    assert!(serde_json::from_str::<LogLevel>("\"ALL\"").is_err());
}

struct ManualClock {
    origin: std::time::Instant,
    read: hexide_testing::Now,
    advance_by: hexide_testing::Wait,
    changed: Notify,
    waiting: mpsc::UnboundedSender<(Timestamp, Timestamp)>,
}
impl ManualClock {
    fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<(Timestamp, Timestamp)>) {
        let (waiting, rx) = mpsc::unbounded_channel();
        let (read, advance_by) = hexide_testing::virtual_time();
        (
            Arc::new(Self {
                origin: read(),
                read,
                advance_by,
                changed: Notify::new(),
                waiting,
            }),
            rx,
        )
    }
    fn advance(&self, seconds: i64) {
        (self.advance_by)(Duration::from_secs(seconds.try_into().unwrap())).unwrap();
        self.changed.notify_waiters();
    }
}
#[async_trait::async_trait]
impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        let elapsed = (self.read)().duration_since(self.origin).as_secs();
        Timestamp::from_second(1_700_000_000 / 60 * 60 + i64::try_from(elapsed).unwrap()).unwrap()
    }
    async fn sleep_until(&self, t: Timestamp) {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            self.waiting.send((self.now(), t)).unwrap();
            if self.now() >= t {
                return;
            }
            changed.await;
        }
    }
}
struct App {
    fail_env: AtomicBool,
    results: mpsc::UnboundedSender<(i64, Result<Output, Error>)>,
}
#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, row: &Schedule) -> Result<Env, Error> {
        if self.fail_env.load(Ordering::SeqCst) {
            Err(sc_invoke::codes::invalid_spec("env denied"))
        } else {
            Ok(Env::from([("SCHEDULE".into(), row.name.clone())]))
        }
    }
    async fn on_result(&self, row: &Schedule, result: &Result<Output, Error>) {
        self.results.send((row.id.0, result.clone())).unwrap();
    }
}
struct TestInvoker {
    started: mpsc::UnboundedSender<Env>,
    cancelled: mpsc::UnboundedSender<()>,
    finish: CancellationToken,
}
#[async_trait::async_trait]
impl Invoker for TestInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("test").unwrap()
    }
    fn validate(&self, spec: &serde_json::Value) -> Result<(), Error> {
        if spec == &serde_json::json!("invalid") {
            Err(sc_invoke::codes::invalid_spec("bad spec"))
        } else {
            Ok(())
        }
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        env: &Env,
        cancel: CancellationToken,
    ) -> Result<Output, Error> {
        self.started.send(env.clone()).unwrap();
        if job.spec == serde_json::json!("panic") {
            panic!("controlled invoker panic");
        }
        if job.spec == serde_json::json!("held") {
            cancel.cancelled().await;
            self.cancelled.send(()).unwrap();
            self.finish.cancelled().await;
            return Err(sc_invoke::codes::cancelled("cancelled"));
        }
        if job.spec == serde_json::json!("release") {
            self.finish.cancelled().await;
        }
        if job.spec == serde_json::json!("long-error") {
            return Err(sc_invoke::codes::exited(
                3,
                format!("a{}", "é".repeat(4000)),
            ));
        }
        if job.spec == serde_json::json!("deep-error") {
            // Exceed serde_json's default nesting limit with a valid sc-error detail.
            let detail = (0..130).fold(sc_error::Field::Null, |field, _| {
                sc_error::Field::List(vec![field])
            });
            return Err(sc_invoke::codes::exited(3, "failed").with_field("nested", detail));
        }
        if job.spec == serde_json::json!("fail") {
            return Err(sc_invoke::codes::exited(3, "failed"));
        }
        if job.spec == serde_json::json!("two-lines") {
            return Ok(vec![
                serde_json::json!({"hook_line": "first"}),
                serde_json::json!({"hook_line": "second"}),
            ]);
        }
        Ok(vec![input.clone()])
    }
}
struct Rig {
    registry: Arc<Invokers>,
    app: Arc<App>,
    clock: Arc<ManualClock>,
    waits: mpsc::UnboundedReceiver<(Timestamp, Timestamp)>,
    results: mpsc::UnboundedReceiver<(i64, Result<Output, Error>)>,
    started: mpsc::UnboundedReceiver<Env>,
    cancelled: mpsc::UnboundedReceiver<()>,
    finish: CancellationToken,
}
fn rig() -> Rig {
    let (started, rx) = mpsc::unbounded_channel();
    let (cancelled, crx) = mpsc::unbounded_channel();
    let finish = CancellationToken::new();
    let mut registry = Invokers::new();
    registry
        .register(Box::new(TestInvoker {
            started,
            cancelled,
            finish: finish.clone(),
        }))
        .unwrap();
    let (tx, results) = mpsc::unbounded_channel();
    let (clock, waits) = ManualClock::new();
    Rig {
        registry: Arc::new(registry),
        app: Arc::new(App {
            fail_env: AtomicBool::new(false),
            results: tx,
        }),
        clock,
        waits,
        results,
        started: rx,
        cancelled: crx,
        finish,
    }
}
fn new(name: &str, spec: &str) -> NewSchedule {
    NewSchedule {
        name: name.into(),
        cron: "0 * * * * *".into(),
        job: Job {
            kind: JobKind::new("test").unwrap(),
            spec: serde_json::json!(spec),
            timeout: Duration::from_secs(10),
        },
        input: serde_json::json!({"ok": true}),
    }
}
fn memory(r: &Rig) -> Cron<MemoryStorage> {
    Cron::new(MemoryStorage::default(), r.registry.clone(), r.app.clone())
        .with_clock(r.clock.clone())
}
async fn roundtrip<S: sc_storage::Writer<Schedule> + sc_storage::Transactional + 'static>(
    cron: &Cron<S>,
) {
    let id = cron.add(new("b", "ok")).await.unwrap();
    cron.add(new("a", "ok")).await.unwrap();
    let rows = cron.list().await.unwrap();
    assert_eq!(
        rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(rows[1].id, id);
    assert_eq!(rows[1].input, serde_json::json!({"ok": true}));
    cron.set_enabled(&id, false).await.unwrap();
    assert!(!cron.list().await.unwrap()[1].enabled);
    cron.remove(&id).await.unwrap();
    assert!(matches!(
        cron.remove(&id).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
    assert!(matches!(
        cron.set_enabled(&id, true).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
    assert!(matches!(
        cron.trigger(&id).await,
        Err(error) if error.code() == codes::SCHEDULE_NOT_FOUND
    ));
}
#[tokio::test]
async fn row_commands_memory() {
    guard(async {
        let r = rig();
        roundtrip(&memory(&r)).await;
    })
    .await;
}

#[tokio::test]
async fn removing_missing_schedule_returns_http_404() {
    use axum::response::IntoResponse;

    let rig = rig();
    let error = memory(&rig)
        .remove(&ScheduleId::from(123))
        .await
        .unwrap_err();
    assert_eq!(error.code(), codes::SCHEDULE_NOT_FOUND);
    assert_eq!(error.class().name(), "NOT_FOUND");
    let response = sc_command::Envelope::<()>::from(Err(error)).into_response();
    assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
}
#[tokio::test]
async fn validation_is_before_write_and_concurrent_add_is_atomic() {
    guard(async {
        let r = rig();
        let c = memory(&r);
        for valid in [
            "0 */5 * * * *",
            "0 0 0 1 1 * 2030",
            "@hourly",
            "@daily",
            "@weekly",
            "@monthly",
            "@yearly",
        ] {
            assert!(CronExpr::parse(valid).is_ok());
        }
        let mut bad = new("bad", "ok");
        bad.cron = "*/5 * * * *".into();
        assert!(matches!(c.add(bad).await, Err(error) if error.code() == codes::INVALID_CRON));
        let mut unknown = new("missing", "ok");
        unknown.job.kind = JobKind::new("missing").unwrap();
        assert!(matches!(
            c.add(unknown).await,
            Err(error) if error.code() == sc_invoke::codes::UNKNOWN_KIND
        ));
        assert!(c.add(new("bad", "invalid")).await.is_err());
        assert!(c.list().await.unwrap().is_empty());
        let storage = MemoryStorage::default();
        let _guard = hexide_testing::HangGuard::new();
        let gate = storage.hold_commit();
        let concurrent = Cron::new(storage, r.registry.clone(), r.app.clone());
        let first = {
            let c = concurrent.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(c.add(new("first", "ok")))
            })
        };
        // The first producer has read its snapshot and is held before commit.
        // Commit a competing add, then force the first adapter transaction to retry.
        gate.wait_entered(&"waiting for producer commit");
        let second = concurrent.add(new("second", "ok")).await.unwrap();
        gate.release();
        let first = hexide_testing::join_guarded(first, &"first producer after release").unwrap();
        assert_ne!(first, second);
        assert_eq!(concurrent.list().await.unwrap().len(), 2);
    })
    .await;
}
#[tokio::test]
async fn trigger_delivers_output_errors_environment_and_logging() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("scratch-cron").unwrap(),
        ));
        let c = memory(&r).with_log(log.clone(), LogLevel::All);
        let id = c.add(new("alpha", "ok")).await.unwrap();
        assert_eq!(
            c.trigger(&id).await.unwrap(),
            vec![serde_json::json!({"ok": true})]
        );
        assert_eq!(r.started.recv().await.unwrap()["SCHEDULE"], "alpha");
        assert!(r.results.recv().await.unwrap().1.is_ok());
        let stored = c.list().await.unwrap().remove(0);
        assert_eq!(stored.last_run_at, Some(r.clock.now()));
        assert!(stored.last_error.is_none());
        let failed = c.add(new("beta", "fail")).await.unwrap();
        assert!(c.trigger(&failed).await.is_err());
        assert_eq!(r.started.recv().await.unwrap()["SCHEDULE"], "beta");
        assert!(r.results.recv().await.unwrap().1.is_err());
        assert_eq!(
            c.list().await.unwrap()[1].last_error.as_ref().unwrap()["code"],
            "INVOKE.EXITED"
        );
        assert_eq!(
            c.list().await.unwrap()[1].last_error.as_ref().unwrap()["details"]["code"],
            3
        );
        r.app.fail_env.store(true, Ordering::SeqCst);
        assert!(c.trigger(&id).await.is_err());
        assert!(r.results.recv().await.unwrap().1.is_err());
        assert!(r.started.try_recv().is_err());
        let events = log.events();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].fields["schedule_id"], serde_json::json!(id.0));
        assert!(
            events
                .iter()
                .all(|e| !format!("{e:?}").contains("SCHEDULE"))
        );
        for (level, expected) in [(LogLevel::Errors, 0), (LogLevel::Off, 0)] {
            r.app.fail_env.store(false, Ordering::SeqCst);
            let c = c.clone().with_log(log.clone(), level);
            log.clear();
            c.trigger(&id).await.unwrap();
            assert_eq!(log.events().len(), expected);
        }
    })
    .await;
}
#[tokio::test]
async fn manual_clock_drives_due_catchup_disabled_and_shutdown_join() {
    guard(async {
    let mut r = rig();
    let c = memory(&r);
    let id = c.add(new("held", "held")).await.unwrap();
    c.add(new("held-two", "held")).await.unwrap();
    let disabled = c.add(new("disabled", "ok")).await.unwrap();
    c.set_enabled(&disabled, false).await.unwrap();
    let cancel = CancellationToken::new();
    let runner = c.run(cancel.clone());
    tokio::pin!(runner);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(600);
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
        // A second clock jump is consumed while both invokes are physically held.
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(180);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    assert!(r.started.try_recv().is_err());
    cancel.cancel();
    tokio::select! { _ = &mut runner => panic!("must join held task"), _ = r.cancelled.recv() => {} }
    tokio::select! { _ = &mut runner => panic!("must join both held tasks"), _ = r.cancelled.recv() => {} }
    assert!(futures_util::poll!(&mut runner).is_pending());
    r.finish.cancel();
    runner.await.unwrap();
    assert!(matches!(
        r.results.recv().await.unwrap().1,
        Err(error) if error.code() == sc_invoke::codes::CANCELLED
    ));
    assert!(matches!(r.results.recv().await.unwrap().1, Err(error) if error.code() == sc_invoke::codes::CANCELLED));
    assert!(
        c.list()
            .await
            .unwrap()
            .iter()
            .find(|x| x.id == id)
            .unwrap()
            .last_error
            .is_some()
    );
    assert!(r.started.try_recv().is_err());

    }).await;
}

async fn settled<F: std::future::Future<Output = Result<(), Error>>>(
    mut runner: std::pin::Pin<&mut F>,
    waits: &mut mpsc::UnboundedReceiver<(Timestamp, Timestamp)>,
    now: Timestamp,
) {
    loop {
        tokio::select! {
            _ = &mut runner => panic!("scheduler returned before cancellation"),
            sample = waits.recv() => { let (observed, target) = sample.unwrap(); if observed == now && target > now { return; } }
        }
    }
}

#[tokio::test]
async fn repeated_minutes_and_trigger_preserve_due_cursor() {
    guard(async {
        let mut r = rig(); let c = memory(&r); let id = c.add(new("minutes", "ok")).await.unwrap();
        let cancel = CancellationToken::new(); let runner = c.run(cancel.clone()); tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(30); c.trigger(&id).await.unwrap(); assert!(r.results.recv().await.unwrap().1.is_ok()); r.started.recv().await.unwrap();
        for advance in [30, 60, 60] {
            r.clock.advance(advance);
            tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
            r.started.recv().await.unwrap();
            settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        }
        cancel.cancel(); runner.await.unwrap(); assert!(r.started.try_recv().is_err());
    }).await;
}
#[tokio::test]
async fn stored_completion_catches_up_once_and_ids_are_not_reused() {
    guard(async {
        let mut r = rig(); let c = memory(&r); let id = c.add(new("restart", "ok")).await.unwrap();
        c.trigger(&id).await.unwrap(); assert!(r.results.recv().await.unwrap().1.is_ok()); r.started.recv().await.unwrap();
        r.clock.advance(600);
        let cancel = CancellationToken::new(); let runner = c.run(cancel.clone()); tokio::pin!(runner);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        r.started.recv().await.unwrap(); settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err()); cancel.cancel(); runner.await.unwrap();
        c.remove(&id).await.unwrap(); assert!(c.add(new("replacement", "ok")).await.unwrap().0 > id.0);
    }).await;
}
async fn guard(future: impl std::future::Future<Output = ()>) {
    let test = std::any::type_name_of_val(&future);
    hexide_testing::await_guarded(future, &test).await;
}

#[tokio::test]
async fn manual_trigger_blocks_scheduled_overlap() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let id = c.add(new("manual-held", "release")).await.unwrap();
        let manual = {
            let c = c.clone();
            tokio::spawn(async move { c.trigger(&id).await })
        };
        r.started.recv().await.unwrap();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(60);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err());
        r.finish.cancel();
        manual.await.unwrap().unwrap();
        assert!(r.results.recv().await.unwrap().1.is_ok());
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn persisted_cursor_covers_never_run_restart_reenable_and_long_completion() {
    guard(async {
        let mut r = rig(); let store = MemoryStorage::default();
        r.clock.advance(30);
        let c = Cron::new(store.clone(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone());
        let id = c.add(new("never-ran", "release")).await.unwrap();
        let first_due = c.list().await.unwrap()[0].next_due_at;
        assert_eq!(first_due, r.clock.now() + jiff::SignedDuration::from_secs(30));
        assert_eq!(ScheduleId::from(id.get()), id);
        r.clock.advance(600);
        // An entirely new Cron sees only persisted state, not an old local cursor.
        let resumed = Cron::new(store.clone(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone());
        let cancel = CancellationToken::new(); let runner = resumed.run(cancel.clone()); tokio::pin!(runner);
        tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
        let next = c.list().await.unwrap()[0].next_due_at;
        assert!(next > r.clock.now());
        assert_ne!(first_due, next);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        r.clock.advance(180);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let after_skips = c.list().await.unwrap()[0].next_due_at;
        assert!(after_skips > r.clock.now());
        assert!(r.started.try_recv().is_err());
        // Finish the old occurrence late; completion must not overwrite its cursor.
        r.finish.cancel();
        tokio::select! { _ = &mut runner => panic!("early return"), result = r.results.recv() => assert!(result.unwrap().1.is_ok()) }
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let row = c.list().await.unwrap().remove(0);
        assert_eq!(row.next_due_at, after_skips); assert_eq!(row.last_run_at, Some(r.clock.now()));
        cancel.cancel(); runner.await.unwrap();
        c.set_enabled(&id, true).await.unwrap(); assert_eq!(c.list().await.unwrap()[0].next_due_at, after_skips);
        c.set_enabled(&id, false).await.unwrap(); r.clock.advance(600);
        c.set_enabled(&id, true).await.unwrap(); let reset = c.list().await.unwrap()[0].next_due_at;
        assert!(reset > r.clock.now()); assert!(reset > after_skips);
        c.trigger(&id).await.unwrap(); assert_eq!(c.list().await.unwrap()[0].next_due_at, reset);
    }).await;
}

#[tokio::test]
async fn row_limit_is_transactional_counts_disabled_and_delete_frees_capacity() {
    guard(async {
        let r = rig();
        let storage = MemoryStorage::default();
        let limited = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_max_schedules(std::num::NonZeroU64::new(1).unwrap());
        let _guard = hexide_testing::HangGuard::new();
        let gate = storage.hold_commit();
        let first = {
            let c = limited.clone();
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(c.add(new("first", "ok")))
            })
        };
        gate.wait_entered(&"waiting for producer commit");
        let id = limited.add(new("winner", "ok")).await.unwrap();
        gate.release();
        let first = hexide_testing::join_guarded(first, &"first producer after release");
        assert!(matches!(first, Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })));
        limited.set_enabled(&id, false).await.unwrap();
        assert!(matches!(
            limited.add(new("disabled-counts", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })
        ));
        limited.remove(&id).await.unwrap();
        limited.add(new("capacity-freed", "ok")).await.unwrap();
        assert_eq!(limited.list().await.unwrap().len(), 1);
        let unlimited = memory(&r);
        for _ in 0..11 {
            unlimited.add(new("unlimited-library", "ok")).await.unwrap();
        }
        assert_eq!(unlimited.list().await.unwrap().len(), 11);
        let lowered = unlimited.with_max_schedules(std::num::NonZeroU64::new(2).unwrap());
        assert!(matches!(
            lowered.add(new("no-new-row", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 2 })
        ));
        assert_eq!(lowered.list().await.unwrap().len(), 11);
    })
    .await;
}
#[path = "result_write_tests.rs"]
mod result_write_tests;

#[tokio::test]
async fn schedule_without_future_occurrence_is_never_due() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let mut expired = new("expired", "ok");
        expired.cron = "0 0 0 1 1 * 2020".into();
        let id = c.add(expired).await.unwrap();
        assert_eq!(c.list().await.unwrap()[0].next_due_at, Timestamp::MAX);
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        assert!(r.started.try_recv().is_err());
        cancel.cancel();
        runner.await.unwrap();
        c.trigger(&id).await.unwrap();
        assert!(r.results.recv().await.unwrap().1.is_ok());
    })
    .await;
}

#[tokio::test]
async fn storage_error_is_logged_and_the_next_tick_retries() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let storage = MemoryStorage::default();
        let c = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone())
            .with_log(log.clone(), LogLevel::Errors);
        c.add(new("retried", "ok")).await.unwrap();
        storage.fail_next_select();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        // The failed scan leaves the loop waiting for its next tick, not returned.
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].level, sc_observability_types::Level::Error);
        assert!(events[0].fields["error"].as_str().unwrap().contains("controlled select failure"));
        assert!(r.started.try_recv().is_err());
        r.clock.advance(60);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn advance_failure_is_logged_and_retried_a_minute_later() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let storage = MemoryStorage::default();
        let c = Cron::new(storage.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone())
            .with_log(log.clone(), LogLevel::Errors);
        let mut hourly = new("hourly", "ok");
        hourly.cron = "0 0 * * * *".into();
        c.add(hourly).await.unwrap();
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        // Bring the hourly row due, then fail its advance transaction once.
        let due = c.list().await.unwrap()[0].next_due_at;
        storage.fail_next_transaction();
        r.clock.advance((due - r.clock.now()).as_secs());
        settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert!(events[0].fields["error"].as_str().unwrap().contains("controlled transaction failure"));
        assert!(r.started.try_recv().is_err());
        // The retry wakes one minute later, well before the next hourly occurrence.
        r.clock.advance(60);
        tokio::select! { _ = &mut runner => panic!("early exit"), result = r.results.recv() => { assert!(result.unwrap().1.is_ok()); } }
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn healthy_idle_loop_keeps_its_one_day_wake() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let cancel = CancellationToken::new();
        let runner = c.run(cancel.clone());
        tokio::pin!(runner);
        let now = r.clock.now();
        let (_, target) = tokio::select! { _ = &mut runner => panic!("early exit"), sample = r.waits.recv() => sample.unwrap() };
        assert_eq!(target, now + jiff::SignedDuration::from_hours(24));
        cancel.cancel();
        runner.await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn stored_error_text_is_bounded_on_a_char_boundary() {
    guard(async {
        let mut r = rig();
        let c = memory(&r);
        let id = c.add(new("long", "long-error")).await.unwrap();
        assert!(c.trigger(&id).await.is_err());
        r.started.recv().await.unwrap();
        let stored = c.list().await.unwrap().remove(0).last_error.unwrap()["message"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(stored, format!("a{}", "é".repeat(2047)));
    })
    .await;
}

#[tokio::test]
async fn add_at_half_minute_uses_next_full_minute() {
    guard(async {
        let r = rig();
        let added = "2030-01-01T12:00:30Z".parse::<Timestamp>().unwrap();
        r.clock.advance((added - r.clock.now()).as_secs());
        let cron = memory(&r);
        cron.add(new("half-minute", "ok")).await.unwrap();
        let expected = "2030-01-01T12:01:00Z".parse::<Timestamp>().unwrap();
        assert_eq!(cron.list().await.unwrap()[0].next_due_at, expected);
    })
    .await;
}
#[tokio::test]
async fn log_levels_emit_each_run_output_and_original_error_without_persisting_lines() {
    guard(async {
        let mut r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("cron-test").unwrap(),
        ));
        let cron = memory(&r).with_log(log.clone(), LogLevel::All);
        let id = cron.add(new("logged", "two-lines")).await.unwrap();
        let expected = serde_json::json!([{"hook_line": "first"},{"hook_line": "second"}]);
        for _ in 0..2 {
            let output = cron.trigger(&id).await.unwrap();
            assert_eq!(serde_json::to_value(output).unwrap(), expected);
            r.started.recv().await.unwrap();
            assert!(r.results.recv().await.unwrap().1.is_ok());
        }
        let events = log.events();
        assert_eq!(events.len(), 2);
        for event in events {
            assert_eq!(event.level, sc_observability_types::Level::Info);
            assert_eq!(event.fields["schedule_id"], serde_json::json!(id.get()));
            assert_eq!(event.fields["outcome_kind"], "Ok");
            assert!(event.fields["duration_ns"].is_u64());
            assert_eq!(event.fields["output"], expected);
            assert!(!serde_json::to_string(&event).unwrap().contains("SCHEDULE"));
        }
        let row = cron.list().await.unwrap().remove(0);
        assert!(!format!("{:?}", row.encode().unwrap()).contains("hook_line"));
        log.clear();
        let errors = cron.clone().with_log(log.clone(), LogLevel::Errors);
        errors.trigger(&id).await.unwrap();
        let failed = errors.add(new("failed", "fail")).await.unwrap();
        let Err(error) = errors.trigger(&failed).await else {
            panic!("expected invocation failure");
        };
        let events = log.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].level, sc_observability_types::Level::Error);
        assert_eq!(events[0].fields["outcome_kind"], "INVOKE.EXITED");
        assert_eq!(
            events[0].fields["error"],
            serde_json::from_str::<serde_json::Value>(&error.to_json()).unwrap()
        );
        log.clear();
        let off = cron.with_log(log.clone(), LogLevel::Off);
        assert!(off.trigger(&failed).await.is_err());
        assert!(log.events().is_empty());
    })
    .await;
}

#[tokio::test]
async fn add_rejects_unrunnable_timeouts_before_writing() {
    guard(async {
        let mut r = rig();
        let mut registry = Invokers::new();
        registry
            .register(Box::new(sc_invoke::ProcessInvoker))
            .unwrap();
        let cron = Cron::new(MemoryStorage::default(), Arc::new(registry), r.app.clone())
            .with_clock(r.clock.clone());
        for timeout in [Duration::ZERO, Duration::from_secs(86_401)] {
            let mut schedule = new("invoke-timeout", "unused");
            schedule.job = Job {
                kind: JobKind::new("process").unwrap(),
                spec: serde_json::json!({"argv": ["unused-timeout-command"]}),
                timeout,
            };
            let Err(error) = cron.add(schedule).await else {
                panic!("expected add-time validation error");
            };
            assert_eq!(error.code(), sc_invoke::codes::INVALID_SPEC);
            assert_eq!(
                error.message(),
                "invalid job spec: Timeout must be 1 ms through 24 h"
            );
            assert!(cron.list().await.unwrap().is_empty());
            assert!(r.results.try_recv().is_err());
        }
    })
    .await;
}

#[tokio::test]
async fn clone_builders_keep_configuration_local_and_share_storage() {
    fn requires_clone<T: Clone>() {}
    requires_clone::<Cron<std::sync::Mutex<()>>>();
    guard(async {
        let r = rig();
        let log = Arc::new(sc_command::observability::RecordingCanonicalLog::new(
            sc_observability_types::ServiceName::new("clone-test").unwrap(),
        ));
        let original = memory(&r).with_log(log.clone(), LogLevel::All);
        let (other_clock, _waits) = ManualClock::new();
        other_clock.advance(120);
        let fork = original
            .clone()
            .with_clock(other_clock.clone())
            .with_log(log.clone(), LogLevel::Off)
            .with_max_schedules(std::num::NonZeroU64::new(1).unwrap());
        let id = fork.add(new("fork", "ok")).await.unwrap();
        original.add(new("original", "ok")).await.unwrap();
        assert!(matches!(
            fork.add(new("limited", "ok")).await,
            Err(error) if CronError::of(&error) == Some(CronError::LimitReached { limit: 1 })
        ));
        assert_eq!(original.list().await.unwrap().len(), 2);
        original.trigger(&id).await.unwrap();
        assert_eq!(log.events().len(), 1);
        assert_eq!(
            fork.list().await.unwrap()[0].last_run_at,
            Some(r.clock.now())
        );
        fork.trigger(&id).await.unwrap();
        assert_eq!(log.events().len(), 1);
        assert_eq!(
            original.list().await.unwrap()[0].last_run_at,
            Some(other_clock.now())
        );
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn shutdown_stops_waiting_for_a_job_that_ignores_cancel_after_the_grace() {
    let _guard = hexide_testing::HangGuard::new();
    let mut r = rig();
    let c = memory(&r);
    c.add(new("ignores-cancel", "release")).await.unwrap();
    let cancel = CancellationToken::new();
    let runner = c.run(cancel.clone());
    tokio::pin!(runner);
    settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
    r.clock.advance(60);
    tokio::select! { _ = &mut runner => panic!("early return"), _ = r.started.recv() => {} }
    cancel.cancel();
    assert!(futures_util::poll!(&mut runner).is_pending());
    tokio::time::advance(DRAIN_GRACE - Duration::from_millis(1)).await;
    assert!(futures_util::poll!(&mut runner).is_pending());
    tokio::time::advance(Duration::from_millis(1)).await;
    runner.await.unwrap();
    // The job never finished: its result was not reported and `finish` was never released.
    assert!(r.results.try_recv().is_err());
    assert!(!r.finish.is_cancelled());
}

#[path = "tests/parser_grammar.rs"]
mod parser_grammar;

#[test]
fn cron_error_codes_round_trip_declared_fields() {
    let invalid = codes::invalid_cron("* *");
    assert_eq!(invalid.to_string(), "invalid cron expression `* *`");
    assert_eq!(
        CronError::of(&invalid),
        Some(CronError::InvalidCron { expression: "* *" })
    );
    let missing = codes::schedule_not_found(7);
    assert_eq!(missing.to_string(), "schedule 7 not found");
    assert_eq!(
        CronError::of(&missing),
        Some(CronError::ScheduleNotFound { id: 7 })
    );
    let limit = codes::limit_reached(3);
    assert_eq!(limit.to_string(), "schedule limit 3 reached");
    assert_eq!(
        CronError::of(&limit),
        Some(CronError::LimitReached { limit: 3 })
    );
}
