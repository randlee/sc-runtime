use super::*;
use futures_util::FutureExt;
use sc_invoke::{ErrorKind, Invokers};
use sc_storage::{AtomicStorage, Filter, StorageQuery, TransactionMode, TransactionSpec};
use std::{collections::HashMap, num::NonZeroU64, panic::AssertUnwindSafe, time::Instant};
use tokio::{sync::Notify, task::JoinSet};
use tokio_util::sync::CancellationToken;

pub struct Cron<S> {
    storage: Arc<S>,
    max_schedules: Option<NonZeroU64>,
    invokers: Arc<Invokers>,
    app: Arc<dyn CronApp>,
    clock: Arc<dyn Clock>,
    log: Option<(sc_command::observability::SharedCanonicalLog, LogLevel)>,
    wake: Arc<Notify>,
    active: Arc<std::sync::Mutex<HashMap<ScheduleId, usize>>>,
}
impl<S> Clone for Cron<S> {
    fn clone(&self) -> Self {
        Self {
            storage: self.storage.clone(),
            max_schedules: self.max_schedules,
            invokers: self.invokers.clone(),
            app: self.app.clone(),
            clock: self.clock.clone(),
            log: self.log.clone(),
            wake: self.wake.clone(),
            active: self.active.clone(),
        }
    }
}
impl<S: StorageQuery<Schedule> + AtomicStorage + 'static> Cron<S> {
    pub fn new(storage: S, invokers: Arc<Invokers>, app: Arc<dyn CronApp>) -> Self {
        Self {
            storage: Arc::new(storage),
            max_schedules: None,
            invokers,
            app,
            clock: Arc::new(SystemClock),
            log: None,
            wake: Arc::new(Notify::new()),
            active: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }
    pub fn with_log(
        mut self,
        log: sc_command::observability::SharedCanonicalLog,
        level: LogLevel,
    ) -> Self {
        self.log = Some((log, level));
        self
    }
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }
    pub fn with_max_schedules(mut self, limit: NonZeroU64) -> Self {
        self.max_schedules = Some(limit);
        self
    }
    pub async fn add(&self, new: NewSchedule) -> Result<ScheduleId, CronError> {
        let cron = CronExpr::parse(&new.cron)?;
        let invoker = self
            .invokers
            .get(&new.job.kind)
            .ok_or_else(|| invoke_error(ErrorKind::UnknownKind, "Unregistered job kind"))?;
        invoker.validate(&new.job.spec)?;
        if !(std::time::Duration::from_millis(1)..=std::time::Duration::from_secs(86400))
            .contains(&new.job.timeout)
        {
            return Err(
                invoke_error(ErrorKind::InvalidSpec, "Timeout must be 1 ms through 24 h").into(),
            );
        }
        let next_due_at = due_after(&cron, self.clock.now());
        let limit = self.max_schedules;
        let template = Schedule {
            id: ScheduleId(0),
            name: new.name,
            cron,
            job: new.job,
            input: new.input,
            enabled: true,
            next_due_at,
            last_run_at: None,
            last_error: None,
        };
        let id = self
            .storage
            .transaction(&spec(), |tx| {
                let mut row = template.clone();
                Box::pin(async move {
                    if let Some(limit) = limit
                        && tx.count::<Schedule>(&Filter::new(vec![])?).await? >= limit.get()
                    {
                        return Ok(None);
                    }
                    let id = tx
                        .read::<IdSequence>(&[StorageValue::Integer(1)])
                        .await?
                        .map_or(1, |r| r.0);
                    let next = id
                        .checked_add(1)
                        .ok_or_else(|| codec_error("id exhausted"))?;
                    tx.write(&IdSequence(next)).await?;
                    row.id = ScheduleId(id);
                    tx.insert(&row).await?;
                    Ok(Some(row.id))
                })
            })
            .await?;
        let id = id.ok_or_else(|| CronError::LimitReached {
            limit: limit.expect("only a configured limit refuses insert").get(),
        })?;
        self.wake.notify_one();
        Ok(id)
    }
    pub async fn list(&self) -> Result<Vec<Schedule>, CronError> {
        let mut rows = self.storage.read_all().await?;
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.0.cmp(&b.id.0)));
        Ok(rows)
    }
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), CronError> {
        if !self.storage.delete(&[StorageValue::Integer(id.0)]).await? {
            return Err(CronError::NotFound(*id));
        }
        self.wake.notify_one();
        Ok(())
    }
    pub async fn set_enabled(&self, id: &ScheduleId, enabled: bool) -> Result<(), CronError> {
        let id = *id;
        let now = self.clock.now();
        let found = self
            .storage
            .transaction(&spec(), |tx| {
                Box::pin(async move {
                    let Some(mut row) = tx.read::<Schedule>(&[StorageValue::Integer(id.0)]).await?
                    else {
                        return Ok(false);
                    };
                    if enabled && !row.enabled {
                        row.next_due_at = due_after(&row.cron, now);
                    }
                    row.enabled = enabled;
                    tx.write(&row).await?;
                    Ok(true)
                })
            })
            .await?;
        if !found {
            return Err(CronError::NotFound(id));
        }
        self.wake.notify_one();
        Ok(())
    }
    pub async fn trigger(&self, id: &ScheduleId) -> Result<Output, CronError> {
        let row = self
            .storage
            .read(&[StorageValue::Integer(id.0)])
            .await?
            .ok_or(CronError::NotFound(*id))?;
        let _activity = Activity::enter(self.active.clone(), *id, true)
            .expect("manual invocations may overlap");
        self.invoke(row, CancellationToken::new()).await
    }
    async fn invoke(&self, row: Schedule, cancel: CancellationToken) -> Result<Output, CronError> {
        let start = Instant::now();
        let future = async {
            let env = self.app.env(&row)?;
            let invoker = self
                .invokers
                .get(&row.job.kind)
                .ok_or_else(|| invoke_error(ErrorKind::UnknownKind, "Unregistered job kind"))?;
            invoker.invoke(&row.job, &row.input, &env, cancel).await
        };
        let result = AssertUnwindSafe(future)
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err(invoke_error(ErrorKind::Panicked, "Invoker panicked")));
        let when = self.clock.now();
        let error = result.as_ref().err().cloned();
        let written = self
            .storage
            .transaction(&spec(), |tx| {
                let error = error.clone();
                Box::pin(async move {
                    if let Some(mut current) = tx
                        .read::<Schedule>(&[StorageValue::Integer(row.id.0)])
                        .await?
                    {
                        current.last_run_at = Some(when);
                        current.last_error = error;
                        tx.write(&current).await?;
                    }
                    Ok(())
                })
            })
            .await;
        self.app.on_result(&row, &result).await;
        self.log_result(row.id, &result, start.elapsed());
        written?;
        result.map_err(CronError::Invoke)
    }
    fn log_result(
        &self,
        id: ScheduleId,
        result: &Result<Output, InvokeError>,
        duration: std::time::Duration,
    ) {
        let Some((log, level)) = &self.log else {
            return;
        };
        if matches!(level, LogLevel::Off) || matches!(level, LogLevel::Errors) && result.is_ok() {
            return;
        }
        let outcome = result.as_ref().map(|_| "success").unwrap_or("failure");
        if let Some(mut event) = sc_command::observability::event(
            log.service_name().clone(),
            "cron.run",
            "invoke",
            sc_observability_types::Level::Info,
            Some(outcome),
            None,
        ) {
            event
                .fields
                .insert("schedule_id".into(), serde_json::json!(id.0));
            event.fields.insert(
                "outcome_kind".into(),
                serde_json::json!(
                    result
                        .as_ref()
                        .err()
                        .map(|e| format!("{:?}", e.kind))
                        .unwrap_or_else(|| "Ok".into())
                ),
            );
            event.fields.insert(
                "duration_ns".into(),
                serde_json::json!(duration.as_nanos().min(u64::MAX as u128) as u64),
            );
            let _ = log.emit(event);
        }
    }
    pub async fn run(&self, cancel: CancellationToken) -> Result<(), CronError> {
        let jobs_cancel = cancel.child_token();
        let mut tasks = JoinSet::new();
        let result = self.run_loop(&cancel, &jobs_cancel, &mut tasks).await;
        jobs_cancel.cancel();
        while tasks.join_next().await.is_some() {}
        result
    }
    async fn advance_due(
        &self,
        id: ScheduleId,
        now: Timestamp,
    ) -> Result<Option<Schedule>, CronError> {
        Ok(self
            .storage
            .transaction(&spec(), |tx| {
                Box::pin(async move {
                    let Some(mut row) = tx.read::<Schedule>(&[StorageValue::Integer(id.0)]).await?
                    else {
                        return Ok(None);
                    };
                    if !row.enabled || row.next_due_at > now {
                        return Ok(None);
                    }
                    row.next_due_at = due_after(&row.cron, now);
                    tx.write(&row).await?;
                    Ok(Some(row))
                })
            })
            .await?)
    }
    async fn run_loop(
        &self,
        cancel: &CancellationToken,
        jobs_cancel: &CancellationToken,
        tasks: &mut JoinSet<Result<Output, CronError>>,
    ) -> Result<(), CronError> {
        loop {
            if cancel.is_cancelled() {
                return Ok(());
            }
            let now = self.clock.now();
            let mut next = now + chrono::Duration::days(1);
            for mut row in self.list().await?.into_iter().filter(|r| r.enabled) {
                let due = row.next_due_at <= now;
                if due {
                    let Some(advanced) = self.advance_due(row.id, now).await? else {
                        continue;
                    };
                    row = advanced;
                }
                next = next.min(row.next_due_at);
                if due && let Some(activity) = Activity::enter(self.active.clone(), row.id, false) {
                    let this = self.clone();
                    let token = jobs_cancel.child_token();
                    tasks.spawn(async move {
                        let _activity = activity;
                        this.invoke(row, token).await
                    });
                }
            }
            tokio::select! {
                _ = cancel.cancelled() => return Ok(()),
                _ = self.wake.notified() => {},
                _ = self.clock.sleep_until(next) => {},
                result = tasks.join_next(), if !tasks.is_empty() => {
                    if let Some(Ok(Err(CronError::Storage(error)))) = result { return Err(CronError::Storage(error)); }
                }
            }
        }
    }
}
fn spec() -> TransactionSpec {
    TransactionSpec::new("scratch-cron", TransactionMode::ReadWrite)
}

struct Activity {
    active: Arc<std::sync::Mutex<HashMap<ScheduleId, usize>>>,
    id: ScheduleId,
}
impl Activity {
    fn enter(
        active: Arc<std::sync::Mutex<HashMap<ScheduleId, usize>>>,
        id: ScheduleId,
        overlap: bool,
    ) -> Option<Self> {
        {
            let mut entries = active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !overlap && entries.contains_key(&id) {
                return None;
            }
            *entries.entry(id).or_default() += 1;
        }
        Some(Self { active, id })
    }
}
impl Drop for Activity {
    fn drop(&mut self) {
        let mut entries = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(count) = entries.get_mut(&self.id) {
            *count -= 1;
            if *count == 0 {
                entries.remove(&self.id);
            }
        }
    }
}

fn due_after(cron: &CronExpr, now: Timestamp) -> Timestamp {
    cron.next(now).unwrap_or(Timestamp::MAX_UTC)
}
