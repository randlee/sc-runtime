#![cfg(test)]
//! Legacy synchronous test provider over the controlled in-memory port.
use sc_cron::{
    CronError, CronStorage, Generation, NewSchedule, RunOutcome, Schedule, ScheduleId,
    ScheduleLimits, ScheduleName, SchedulePage, ScheduleQuery, ScheduleStore, Timestamp,
};
use std::future::Future;
pub(crate) struct MemoryStore(CronStorage);
#[cfg(test)]
pub(crate) fn wait<T: Send>(future: impl Future<Output = T> + Send) -> T {
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(future)
            })
            .join()
            .unwrap()
    })
}
impl MemoryStore {
    pub(crate) fn new() -> Self {
        Self(CronStorage::new(
            super::test_adapter::TestAdapter::default(),
            ScheduleLimits::default(),
        ))
    }
}
impl ScheduleStore for MemoryStore {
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
