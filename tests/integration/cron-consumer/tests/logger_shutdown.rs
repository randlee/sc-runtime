//! Real adapter ownership during worker shutdown.
use sc_command::observability::{CanonicalLog, RecordingCanonicalLog};
use sc_cron::{
    CronRow, CronStorage, Job, ManualClock, RunOutcome, ScheduleLimits, Scheduler, SeqJitter,
    StopDecision,
};
use sc_observability_types::{LogEvent, ServiceName, v2};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use sc_storage::{
    AtomicStorage, Filter, Order, Storage, StorageError, StorageValue, Transaction,
    TransactionFuture, TransactionSpec,
};
use std::{
    future::Future,
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{oneshot, watch};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), StorageError> {
        Ok(())
    }
}
struct GateState {
    db: SharedDb,
    entered: std::sync::Mutex<Option<oneshot::Sender<()>>>,
    release: tokio::sync::Notify,
}
#[derive(Clone)]
struct GateAdapter(Arc<GateState>);
impl Storage<CronRow> for GateAdapter {
    async fn read(&self, key: &[StorageValue]) -> Result<Option<CronRow>, StorageError> {
        self.0.db.read(key).await
    }
    async fn read_all(&self) -> Result<Vec<CronRow>, StorageError> {
        self.0.db.read_all().await
    }
    async fn write(&self, row: &CronRow) -> Result<(), StorageError> {
        self.0.db.write(row).await
    }
    async fn read_where(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<CronRow>, StorageError> {
        self.0.db.read_where(filter, order, limit).await
    }
    async fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
        <SharedDb as Storage<CronRow>>::count(&self.0.db, filter).await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, StorageError> {
        <SharedDb as Storage<CronRow>>::delete(&self.0.db, key).await
    }
}
impl AtomicStorage for GateAdapter {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        let entered = self.0.entered.lock().unwrap().take();
        if let Some(entered) = entered {
            let _ = entered.send(());
            self.0.release.notified().await;
        }
        self.0.db.transaction(spec, producer).await
    }
}
struct TimeoutLog {
    recording: RecordingCanonicalLog,
    timed_out: watch::Sender<bool>,
}
impl CanonicalLog for TimeoutLog {
    fn service_name(&self) -> &ServiceName {
        self.recording.service_name()
    }
    fn emit(&self, event: LogEvent) -> Result<(), v2::EventError> {
        let timeout = event.action.as_str() == "shutdown.worker_timeout";
        self.recording.emit(event)?;
        if timeout {
            self.timed_out.send_replace(true);
        }
        Ok(())
    }
}
struct Idle;
#[async_trait::async_trait]
impl Job for Idle {
    async fn run(&self, _: &serde_json::Value, _: Instant) -> RunOutcome {
        RunOutcome::Ok
    }
    async fn should_stop(&self, _: &serde_json::Value) -> StopDecision {
        StopDecision::Continue
    }
}
#[tokio::test]
async fn shutdown_timeout_joins_active_store_before_releasing_real_logger() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("cron.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(connection);
    let db = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    let (entered, ready) = oneshot::channel();
    let adapter = GateAdapter(Arc::new(GateState {
        db,
        entered: std::sync::Mutex::new(Some(entered)),
        release: tokio::sync::Notify::new(),
    }));
    let (timed_out, mut timeout_seen) = watch::channel(false);
    let log = Arc::new(TimeoutLog {
        recording: RecordingCanonicalLog::new(ServiceName::new("lifecycle").unwrap()),
        timed_out,
    });
    let lifetime = Arc::downgrade(&log);
    let store = Arc::new(CronStorage::new(adapter.clone(), ScheduleLimits::default()));
    let scheduler = Scheduler::new_with_logger(
        store.clone(),
        Arc::new(ManualClock::new("2026-10-19T00:00:00Z".parse().unwrap())),
        Arc::new(SeqJitter::default()),
        log.clone(),
    );
    let worker = scheduler.spawn_worker(Arc::new(Idle));
    tokio::time::timeout(ManualClock::HANG_GUARD, ready)
        .await
        .unwrap()
        .unwrap();
    drop(scheduler);
    drop(store);
    drop(log);
    let mut shutdown =
        Box::pin(worker.shutdown(tokio::time::Instant::now() - Duration::from_secs(1)));
    std::future::poll_fn(|cx| {
        assert!(
            shutdown.as_mut().poll(cx).is_pending(),
            "shutdown must join the active store after its deadline"
        );
        std::task::Poll::Ready(())
    })
    .await;
    tokio::select! {
        seen = tokio::time::timeout(ManualClock::HANG_GUARD, timeout_seen.wait_for(|seen| *seen)) => { seen.unwrap().unwrap(); }
        result = &mut shutdown => panic!("shutdown returned before gated store: {result}"),
    }
    assert!(
        lifetime.upgrade().is_some(),
        "real store retains injected logger while gated"
    );
    adapter.0.release.notify_one();
    assert!(
        !tokio::time::timeout(ManualClock::HANG_GUARD, shutdown)
            .await
            .unwrap()
    );
    assert!(
        lifetime.upgrade().is_none(),
        "no injected logger Arc survives shutdown return"
    );
}
