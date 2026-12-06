#![cfg(test)]
use super::*;
use crate::implementation::Cron;
use sc_invoke::{ErrorKind, Invoker, Invokers, JobKind};
use sc_storage::conformance::MemoryStorage;
use std::{
    sync::atomic::{AtomicBool, AtomicI64, Ordering},
    time::Duration,
};
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

struct ManualClock {
    seconds: AtomicI64,
    changed: Notify,
    waiting: mpsc::UnboundedSender<(Timestamp, Timestamp)>,
}
impl ManualClock {
    fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<(Timestamp, Timestamp)>) {
        let (waiting, rx) = mpsc::unbounded_channel();
        (
            Arc::new(Self {
                seconds: AtomicI64::new(1_700_000_000 / 60 * 60),
                changed: Notify::new(),
                waiting,
            }),
            rx,
        )
    }
    fn advance(&self, seconds: i64) {
        self.seconds.fetch_add(seconds, Ordering::SeqCst);
        self.changed.notify_waiters();
    }
}
#[async_trait::async_trait]
impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(self.seconds.load(Ordering::SeqCst), 0).unwrap()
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
    results: mpsc::UnboundedSender<(i64, Result<Output, InvokeError>)>,
}
#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, row: &Schedule) -> Result<Env, InvokeError> {
        if self.fail_env.load(Ordering::SeqCst) {
            Err(InvokeError::new(ErrorKind::InvalidSpec, "env denied"))
        } else {
            Ok(Env::from([("SCHEDULE".into(), row.name.clone())]))
        }
    }
    async fn on_result(&self, row: &Schedule, result: &Result<Output, InvokeError>) {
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
    fn validate(&self, spec: &serde_json::Value) -> Result<(), InvokeError> {
        if spec == &serde_json::json!("invalid") {
            Err(InvokeError::new(ErrorKind::InvalidSpec, "bad spec"))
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
    ) -> Result<Output, InvokeError> {
        self.started.send(env.clone()).unwrap();
        if job.spec == serde_json::json!("held") {
            cancel.cancelled().await;
            self.cancelled.send(()).unwrap();
            self.finish.cancelled().await;
            return Err(InvokeError::new(ErrorKind::Cancelled, "cancelled"));
        }
        if job.spec == serde_json::json!("release") {
            self.finish.cancelled().await;
        }
        if job.spec == serde_json::json!("panic") {
            panic!("controlled invoker panic");
        }
        if job.spec == serde_json::json!("fail") {
            return Err(InvokeError::new(
                ErrorKind::Exited { code: Some(3) },
                "failed",
            ));
        }
        Ok(vec![input.clone()])
    }
}
struct Rig {
    registry: Arc<Invokers>,
    app: Arc<App>,
    clock: Arc<ManualClock>,
    waits: mpsc::UnboundedReceiver<(Timestamp, Timestamp)>,
    results: mpsc::UnboundedReceiver<(i64, Result<Output, InvokeError>)>,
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
async fn roundtrip<S: sc_storage::StorageQuery<Schedule> + sc_storage::AtomicStorage + 'static>(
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
        Err(CronError::NotFound(_))
    ));
    assert!(matches!(
        cron.set_enabled(&id, true).await,
        Err(CronError::NotFound(_))
    ));
    assert!(matches!(
        cron.trigger(&id).await,
        Err(CronError::NotFound(_))
    ));
}
#[tokio::test]
async fn row_commands_memory_and_real_sqlite() {
    guard(async {
    let r = rig();
    roundtrip(&memory(&r)).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    rusqlite::Connection::open(&path).unwrap().execute_batch("CREATE TABLE scratch_schedules(id INTEGER PRIMARY KEY,name TEXT NOT NULL,body TEXT NOT NULL); CREATE TABLE scratch_cron_sequence(key INTEGER PRIMARY KEY,next_id INTEGER NOT NULL)").unwrap();
    struct Observer;
    impl sc_runtime_db_sqlite::SqliteObservability for Observer {
        fn emit(
            &self,
            _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
        ) -> Result<(), StorageError> {
            Ok(())
        }
    }
    let db =
        sc_runtime_db_sqlite::SharedDb::new(&path, Arc::new(Observer), Default::default()).unwrap();
    roundtrip(&Cron::new(db, r.registry, r.app).with_clock(r.clock)).await;

    }).await;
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
        assert!(matches!(c.add(bad).await, Err(CronError::InvalidCron(_))));
        let mut unknown = new("missing", "ok");
        unknown.job.kind = JobKind::new("missing").unwrap();
        assert!(matches!(
            c.add(unknown).await,
            Err(CronError::Invoke(InvokeError {
                kind: ErrorKind::UnknownKind,
                ..
            }))
        ));
        assert!(c.add(new("bad", "invalid")).await.is_err());
        assert!(c.list().await.unwrap().is_empty());
        let storage = MemoryStorage::default();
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
        let witness = gate.clone();
        tokio::task::spawn_blocking(move || witness.wait_parked())
            .await
            .unwrap();
        let second = concurrent.add(new("second", "ok")).await.unwrap();
        gate.release();
        let first = tokio::task::spawn_blocking(move || first.join().unwrap())
            .await
            .unwrap()
            .unwrap();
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
        r.started.recv().await.unwrap();
        assert!(r.results.recv().await.unwrap().1.is_err());
        assert!(matches!(
            c.list().await.unwrap()[1].last_error.as_ref().unwrap().kind,
            ErrorKind::Exited { code: Some(3) }
        ));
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
        Err(InvokeError {
            kind: ErrorKind::Cancelled,
            ..
        })
    ));
    assert!(matches!(r.results.recv().await.unwrap().1, Err(InvokeError { kind: ErrorKind::Cancelled, .. })));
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

async fn settled<F: std::future::Future<Output = Result<(), CronError>>>(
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
    tokio::time::timeout(Duration::from_secs(1800), future)
        .await
        .expect("test hung; this timer is only a failure backstop");
}

#[tokio::test]
async fn manual_trigger_blocks_scheduled_overlap_and_panics_are_results() {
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
        let id = c.add(new("panics", "panic")).await.unwrap();
        assert!(matches!(
            c.trigger(&id).await,
            Err(CronError::Invoke(InvokeError {
                kind: ErrorKind::Panicked,
                ..
            }))
        ));
        assert!(matches!(
            r.results.recv().await.unwrap().1,
            Err(InvokeError {
                kind: ErrorKind::Panicked,
                ..
            })
        ));
    })
    .await;
}
