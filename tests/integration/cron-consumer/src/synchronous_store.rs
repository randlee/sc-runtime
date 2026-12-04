//! Test-owned synchronous ScheduleStore over a real, persisted application database.
use sc_cron::{
    CronError, CronStorage, Generation, NewSchedule, RunOutcome, Schedule, ScheduleId,
    ScheduleLimits, ScheduleName, SchedulePage, ScheduleQuery, ScheduleStore, StoreError,
    StoreErrorKind, Timestamp,
};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use std::{future::Future, path::Path, sync::Arc};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct SynchronousStore(CronStorage);
fn failure(error: impl std::error::Error + Send + Sync + 'static) -> CronError {
    StoreError::new(StoreErrorKind::Other, "consumer_store_failed")
        .with_source(error)
        .into()
}
fn wait<T: Send>(future: impl Future<Output = T> + Send) -> T {
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                    .expect("test runtime")
                    .block_on(future)
            })
            .join()
            .expect("test store thread")
    })
}
impl SynchronousStore {
    pub fn open(path: &Path) -> Result<Self, CronError> {
        Self::open_with_limits(path, ScheduleLimits::default())
    }
    pub fn open_with_limits(path: &Path, limits: ScheduleLimits) -> Result<Self, CronError> {
        let connection = rusqlite::Connection::open(path).map_err(failure)?;
        let exists: bool = connection.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='sc_cron_schedule')", [], |row| row.get(0)).map_err(failure)?;
        if !exists {
            connection
                .execute_batch(sc_cron::SQLITE_SCHEMA)
                .map_err(failure)?;
        }
        drop(connection);
        let adapter = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default())
            .map_err(failure)?;
        Ok(Self(CronStorage::new(adapter, limits)))
    }
}
impl ScheduleStore for SynchronousStore {
    fn limits(&self) -> ScheduleLimits {
        self.0.limits()
    }
    fn query(&self, query: &ScheduleQuery) -> Result<SchedulePage, CronError> {
        wait(self.0.query(query))
    }
    fn create(&self, row: &NewSchedule, at: Timestamp) -> Result<Schedule, CronError> {
        wait(self.0.create(row, at))
    }
    fn get(&self, id: ScheduleId) -> Result<Option<Schedule>, CronError> {
        wait(self.0.get(id))
    }
    fn list_active(&self) -> Result<Vec<Schedule>, CronError> {
        wait(self.0.list_active())
    }
    fn record_run(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        outcome: &RunOutcome,
    ) -> Result<bool, CronError> {
        wait(self.0.record_run(id, generation, at, outcome))
    }
    fn set_next(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
    ) -> Result<bool, CronError> {
        wait(self.0.set_next(id, generation, at))
    }
    fn stop(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        wait(self.0.stop(id, generation, at, reason))
    }
    fn set_enabled(&self, name: &ScheduleName, enabled: bool) -> Result<bool, CronError> {
        wait(self.0.set_enabled(name, enabled))
    }
    fn disable(
        &self,
        id: ScheduleId,
        generation: Generation,
        at: Timestamp,
        reason: &str,
    ) -> Result<bool, CronError> {
        wait(self.0.disable(id, generation, at, reason))
    }
    fn set_enabled_many(&self, flags: &[(ScheduleName, bool)]) -> Result<bool, CronError> {
        wait(self.0.set_enabled_many(flags))
    }
    fn replace_and_set_enabled(
        &self,
        row: &NewSchedule,
        enabled: bool,
        at: Timestamp,
        flags: &[(ScheduleName, bool)],
    ) -> Result<Option<Schedule>, CronError> {
        wait(self.0.replace_and_set_enabled(row, enabled, at, flags))
    }
}
