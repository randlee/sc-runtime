//! Real damaged-file behavior through the application's SQLite adapter.
use sc_command::observability::CanonicalLog;
use sc_cron::{
    Clock, CronError, CronStorage, Job, ManualClock, RunOutcome, ScheduleLimits, ScheduleSpec,
    Scheduler, SeqJitter, StopDecision, StoreErrorKind,
};
use sc_observability_types::{LogEvent, ServiceName, v2};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{StorageError, StorageErrorKind};
use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}

struct Events {
    service: ServiceName,
    events: watch::Sender<Vec<LogEvent>>,
}
impl CanonicalLog for Events {
    fn service_name(&self) -> &ServiceName {
        &self.service
    }
    fn emit(&self, event: LogEvent) -> Result<(), v2::EventError> {
        self.events.send_modify(|events| events.push(event));
        Ok(())
    }
}
#[derive(Default)]
struct Probe(AtomicUsize);
#[async_trait::async_trait]
impl Job for Probe {
    async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
        self.0.fetch_add(1, Ordering::SeqCst);
        RunOutcome::Ok
    }
    async fn should_stop(&self, _: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
}
async fn wait_action(events: &watch::Sender<Vec<LogEvent>>, action: &str) {
    wait_action_count(events, action, 1).await;
}
async fn wait_action_count(events: &watch::Sender<Vec<LogEvent>>, action: &str, count: usize) {
    let mut receiver = events.subscribe();
    tokio::time::timeout(
        ManualClock::HANG_GUARD,
        receiver.wait_for(|rows| {
            rows.iter()
                .filter(|event| event.action.as_str() == action)
                .count()
                >= count
        }),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn damaged_database_fails_initial_load_and_later_reload_without_losing_slots() {
    for later in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("damaged.db");
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
        drop(connection);
        let adapter =
            SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
        let store = Arc::new(CronStorage::new(adapter, ScheduleLimits::default()));
        let clock = Arc::new(ManualClock::new("2026-10-19T00:00:00Z".parse().unwrap()));
        let (events, _) = watch::channel(Vec::new());
        let logger = Arc::new(Events {
            service: ServiceName::new("damaged-db").unwrap(),
            events: events.clone(),
        });
        let scheduler = Scheduler::new_with_logger(
            store,
            clock.clone(),
            Arc::new(SeqJitter::default()),
            logger,
        )
        .with_reload_poll(Duration::from_secs(10));
        scheduler
            .start(
                ScheduleSpec::new(
                    "retained",
                    "0 * * * * *",
                    Duration::from_secs(20),
                    serde_json::json!({}),
                )
                .unwrap(),
            )
            .await
            .unwrap();
        if !later {
            std::fs::write(&path, b"this is a damaged sqlite database file").unwrap();
        }
        let job = Arc::new(Probe::default());
        let parks = clock.parks();
        let worker = scheduler.spawn_worker(job.clone());
        if later {
            clock.wait_parks_above(parks).await;
            std::fs::write(&path, b"this is a damaged sqlite database file").unwrap();
            clock.advance(chrono::Duration::seconds(10));
        }
        wait_action(&events, "schedule.reload_failed").await;
        let parks = clock.parks();
        clock.advance(chrono::Duration::seconds(60));
        wait_action_count(&events, "schedule.reload_failed", 2).await;
        clock.wait_parked_at(parks, clock.now()).await;
        if later {
            wait_action(&events, "run.launched").await;
        } else {
            assert_eq!(
                job.0.load(Ordering::SeqCst),
                0,
                "a failed initial load has no slots"
            );
            assert!(
                !events
                    .borrow()
                    .iter()
                    .any(|event| event.action.as_str() == "run.launched")
            );
        }
        worker
            .shutdown(tokio::time::Instant::now() + ManualClock::HANG_GUARD)
            .await;
    }
}

#[tokio::test]
async fn damaged_database_fails_a_read_with_the_real_storage_error() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("damaged.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(connection);
    let adapter =
        SharedDb::new(&path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    std::fs::write(&path, b"this is a damaged sqlite database file").unwrap();
    let store = CronStorage::new(adapter, ScheduleLimits::default());
    let error = store.list_active().await.unwrap_err();
    let CronError::Store(error) = error else {
        panic!("expected a store error")
    };
    assert_eq!(error.kind(), StoreErrorKind::Other);
    let source = error
        .source()
        .unwrap()
        .downcast_ref::<StorageError>()
        .unwrap();
    assert_eq!(source.kind(), StorageErrorKind::Other);
}
