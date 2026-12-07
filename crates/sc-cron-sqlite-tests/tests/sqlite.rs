use sc_cron::{Clock, Cron, CronApp, CronError, NewSchedule, Schedule, Timestamp};
use sc_invoke::{Env, ErrorKind, InvokeError, Invoker, Invokers, Job, JobKind, Output};
use sc_storage::StorageError;
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

struct ManualClock;
#[async_trait::async_trait]
impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(1_700_000_000 / 60 * 60, 0).unwrap()
    }
    async fn sleep_until(&self, _: Timestamp) {
        std::future::pending().await
    }
}
struct App;
#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, row: &Schedule) -> Result<Env, InvokeError> {
        Ok(Env::from([("SCHEDULE".into(), row.name.clone())]))
    }
}
struct TestInvoker;
#[async_trait::async_trait]
impl Invoker for TestInvoker {
    fn kind(&self) -> JobKind {
        JobKind::new("test").unwrap()
    }
    fn validate(&self, _: &serde_json::Value) -> Result<(), InvokeError> {
        Ok(())
    }
    async fn invoke(
        &self,
        job: &Job,
        input: &serde_json::Value,
        _: &Env,
        _: CancellationToken,
    ) -> Result<Output, InvokeError> {
        if job.spec == serde_json::json!("fail") {
            Err(InvokeError {
                kind: ErrorKind::Exited { code: Some(3) },
                message: "failed".into(),
            })
        } else {
            Ok(vec![input.clone()])
        }
    }
}
struct Rig {
    registry: Arc<Invokers>,
    app: Arc<App>,
    clock: Arc<ManualClock>,
}
fn rig() -> Rig {
    let mut registry = Invokers::new();
    registry.register(Box::new(TestInvoker)).unwrap();
    Rig {
        registry: Arc::new(registry),
        app: Arc::new(App),
        clock: Arc::new(ManualClock),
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
async fn guard(future: impl std::future::Future<Output = ()>) {
    tokio::time::timeout(Duration::from_secs(1800), future)
        .await
        .expect("test hung; this timer is only a failure backstop");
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
async fn row_commands_real_sqlite() {
    guard(async {
    let r = rig();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    rusqlite::Connection::open(&path).unwrap().execute_batch("CREATE TABLE sc_cron_schedules(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL,body TEXT NOT NULL)").unwrap();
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
async fn real_sqlite_limit_and_completion_survive_reopen() {
    guard(async {
        struct Observer;
        impl sc_runtime_db_sqlite::SqliteObservability for Observer {
            fn emit(&self, _: sc_runtime_db_sqlite::SqliteObservabilityEvent) -> Result<(), StorageError> { Ok(()) }
        }
        let r = rig();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("persisted.db");
        rusqlite::Connection::open(&path).unwrap().execute_batch("CREATE TABLE sc_cron_schedules(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL,body TEXT NOT NULL)").unwrap();
        let open = || sc_runtime_db_sqlite::SharedDb::new(&path, Arc::new(Observer), Default::default()).unwrap();
        let c = Cron::new(open(), r.registry.clone(), r.app.clone()).with_clock(r.clock.clone()).with_max_schedules(std::num::NonZeroU64::new(1).unwrap());
        let (first, second) = tokio::join!(c.add(new("one", "fail")), c.add(new("two", "fail")));
        let id = match (first, second) {
            (Ok(id), Err(CronError::LimitReached { limit: 1 })) | (Err(CronError::LimitReached { limit: 1 }), Ok(id)) => id,
            other => panic!("exactly one insert must fit: {other:?}"),
        };
        c.set_enabled(&id, false).await.unwrap();
        assert!(matches!(c.add(new("disabled-counts", "ok")).await, Err(CronError::LimitReached { limit: 1 })));
        let Err(CronError::Invoke(error)) = c.trigger(&id).await else { panic!("expected invoke error"); };
        let due = c.list().await.unwrap()[0].next_due_at;
        drop(c);
        let reopened = Cron::new(open(), r.registry, r.app).with_clock(r.clock.clone());
        let rows = reopened.list().await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert!(!rows[0].enabled);
        assert_eq!(rows[0].next_due_at, due);
        assert_eq!(rows[0].last_run_at, Some(r.clock.now()));
        assert_eq!(serde_json::to_value(&rows[0].last_error).unwrap(), serde_json::json!(error));
        reopened.remove(&id).await.unwrap();
        assert!(reopened.add(new("replacement", "ok")).await.unwrap().get() > id.get());
    }).await;
}
