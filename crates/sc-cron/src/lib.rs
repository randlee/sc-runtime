#![forbid(unsafe_code)]
pub mod codes;
use sc_error::Error;
use sc_invoke::{Env, Invokers, Job, Output};
use sc_observability_types::Level::{Error as LogError, Info};
use sc_storage::{Filter, Query, Transactional, Tx, Writer};
use sc_storage::{StorageRow, StorageValue};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use std::{collections::HashMap, num::NonZeroU64, time::Instant};
use tokio::{sync::Notify, task::JoinSet};
use tokio_util::sync::CancellationToken;
const DRAIN_GRACE: std::time::Duration = std::time::Duration::from_secs(5);
pub type Timestamp = jiff::Timestamp;

#[derive(Clone, Debug)]
pub struct CronExpr(String, croner::Cron);
impl CronExpr {
    pub fn parse(s: &str) -> Result<Self, Error> {
        if s.trim_start().starts_with('@')
            && !matches!(s, "@hourly" | "@daily" | "@weekly" | "@monthly" | "@yearly")
        {
            return Err(codes::invalid_cron(s));
        }
        croner::parser::CronParser::builder()
            .seconds(croner::parser::Seconds::Required)
            .year(croner::parser::Year::Optional)
            .alternative_weekdays(true)
            .dom_and_dow(true)
            .sloppy_ranges(true)
            .build()
            .parse(s)
            .map(|x| Self(s.into(), x))
            .map_err(|_| codes::invalid_cron(s))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    fn next(&self, after: Timestamp) -> Option<Timestamp> {
        self.1
            .find_next_occurrence(&after.to_zoned_datetime(jiff::tz::TimeZone::UTC), false)
            .ok()
            .map(|next| next.timestamp())
    }
}
impl Serialize for CronExpr {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
impl<'de> Deserialize<'de> for CronExpr {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScheduleId(i64);
impl From<i64> for ScheduleId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}
impl ScheduleId {
    pub fn get(&self) -> i64 {
        self.0
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Schedule {
    pub id: ScheduleId,
    pub name: String,
    pub cron: CronExpr,
    pub job: Job,
    pub input: serde_json::Value,
    pub enabled: bool,
    pub next_due_at: Timestamp,
    pub last_run_at: Option<Timestamp>,
    pub last_error: Option<serde_json::Value>,
}
pub struct NewSchedule {
    pub name: String,
    pub cron: String,
    pub job: Job,
    pub input: serde_json::Value,
}
pub use codes::CronError;
impl StorageRow for Schedule {
    const TABLE: &'static str = "sc_cron_schedules";
    const COLUMNS: &'static [&'static str] = &["id", "name", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<StorageValue>, Error> {
        Ok(vec![
            StorageValue::Integer(self.id.0),
            StorageValue::Text(self.name.clone()),
            StorageValue::Text(serde_json::to_string(self).map_err(codec_error)?),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, Error> {
        match values.as_slice() {
            [
                StorageValue::Integer(id),
                StorageValue::Text(name),
                StorageValue::Text(body),
            ] => {
                let mut row: Self = serde_json::from_str(body).map_err(codec_error)?;
                if row.name == *name {
                    row.id = ScheduleId(*id);
                    Ok(row)
                } else {
                    Err(codec_error("row name mismatch"))
                }
            }
            _ => Err(codec_error("invalid schedule row")),
        }
    }
}
fn codec_error(e: impl std::fmt::Display) -> Error {
    sc_storage::codes::schema_mismatch(e.to_string())
}

fn outcome_kind(error: &Error) -> String {
    match sc_invoke::InvokeError::of(error) {
        Some(sc_invoke::InvokeError::InvalidSpec { .. }) => "InvalidSpec".into(),
        Some(sc_invoke::InvokeError::UnknownKind { .. }) => "UnknownKind".into(),
        Some(sc_invoke::InvokeError::DuplicateKind { .. }) => "DuplicateKind".into(),
        Some(sc_invoke::InvokeError::SpawnFailed { .. }) => "SpawnFailed".into(),
        Some(sc_invoke::InvokeError::Exited { code, .. }) => {
            format!("Exited {{ code: Some({code}) }}")
        }
        Some(sc_invoke::InvokeError::Killed { .. }) => "Exited { code: None }".into(),
        Some(sc_invoke::InvokeError::BadOutput { item, .. }) => {
            format!("BadOutput {{ item: {item} }}")
        }
        Some(sc_invoke::InvokeError::Panicked { .. }) => "Panicked".into(),
        Some(sc_invoke::InvokeError::TimedOut { .. }) => "TimedOut".into(),
        Some(sc_invoke::InvokeError::Cancelled { .. }) => "Cancelled".into(),
        None => error.code().wire().to_owned(),
    }
}
#[async_trait::async_trait]
pub trait CronApp: Send + Sync {
    fn env(&self, schedule: &Schedule) -> Result<Env, Error>;
    async fn on_result(&self, _schedule: &Schedule, _result: &Result<Output, Error>) {}
}
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    All,
    Errors,
    Off,
}
#[async_trait::async_trait]
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
    async fn sleep_until(&self, t: Timestamp);
}
struct SystemClock;
#[async_trait::async_trait]
impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
    async fn sleep_until(&self, t: Timestamp) {
        let duration = Duration::try_from(t - self.now()).unwrap_or_default();
        tokio::time::sleep(duration).await; // allow: Clock adapter waits for its deadline (ADR-RUN-0011 point 6).
    }
}
#[cfg(test)]
mod tests;

pub struct Cron<S> {
    storage: Arc<S>,
    max_schedules: Option<NonZeroU64>,
    invokers: Arc<Invokers>,
    app: Arc<dyn CronApp>,
    clock: Arc<dyn Clock>,
    log: Option<(sc_command::observability::SharedCanonicalLog, LogLevel)>,
    wake: Arc<Notify>,
    active: Active,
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
impl<S: Writer<Schedule> + Transactional + 'static> Cron<S> {
    pub fn new(storage: S, invokers: Arc<Invokers>, app: Arc<dyn CronApp>) -> Self {
        Self {
            storage: Arc::new(storage),
            max_schedules: None,
            invokers,
            app,
            clock: Arc::new(SystemClock),
            log: None,
            wake: Arc::new(Notify::new()),
            active: Arc::new(Mutex::new(HashMap::new())),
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
    pub async fn add(&self, new: NewSchedule) -> Result<ScheduleId, Error> {
        let cron = CronExpr::parse(&new.cron)?;
        let invoker = self
            .invokers
            .get(&new.job.kind)
            .ok_or_else(|| sc_invoke::codes::unknown_kind(new.job.kind.as_str()))?;
        invoker.validate(&new.job.spec)?;
        if !(std::time::Duration::from_millis(1)..=std::time::Duration::from_secs(86400))
            .contains(&new.job.timeout)
        {
            return Err(sc_invoke::codes::invalid_spec(
                "Timeout must be 1 ms through 24 h",
            ));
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
            .transaction(|tx| {
                let row = template.clone();
                Box::pin(async move {
                    if let Some(limit) = limit
                        && tx.count::<Schedule>(&Filter::all()).await? >= limit.get()
                    {
                        return Ok(Err(limit.get()));
                    }
                    let key = tx.insert(&row).await?;
                    match key.as_slice() {
                        [StorageValue::Integer(id)] => Ok(Ok(ScheduleId(*id))),
                        _ => Err(codec_error("generated schedule key must be one integer")),
                    }
                })
            })
            .await?
            .map_err(codes::limit_reached)?;
        self.wake.notify_one();
        Ok(id)
    }
    pub async fn list(&self) -> Result<Vec<Schedule>, Error> {
        let mut rows = self.storage.select(&Query::new(Filter::all())).await?;
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.0.cmp(&b.id.0)));
        Ok(rows)
    }
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), Error> {
        if !self.storage.delete(&[StorageValue::Integer(id.0)]).await? {
            return Err(codes::not_found(id.get()));
        }
        self.wake.notify_one();
        Ok(())
    }
    pub async fn set_enabled(&self, id: &ScheduleId, enabled: bool) -> Result<(), Error> {
        let id = *id;
        let now = self.clock.now();
        let found = self
            .storage
            .transaction(|tx| {
                Box::pin(async move {
                    let Some(mut row) = tx.get::<Schedule>(&[StorageValue::Integer(id.0)]).await?
                    else {
                        return Ok(false);
                    };
                    if enabled && !row.enabled {
                        row.next_due_at = due_after(&row.cron, now);
                    }
                    row.enabled = enabled;
                    tx.upsert(&row).await?;
                    Ok(true)
                })
            })
            .await?;
        if !found {
            return Err(codes::not_found(id.get()));
        }
        self.wake.notify_one();
        Ok(())
    }
    pub async fn trigger(&self, id: &ScheduleId) -> Result<Output, Error> {
        let row = self
            .storage
            .get(&[StorageValue::Integer(id.0)])
            .await?
            .ok_or_else(|| codes::not_found(id.get()))?;
        let _activity = Activity::enter(self.active.clone(), *id);
        self.invoke(row, CancellationToken::new()).await
    }
    async fn invoke(&self, row: Schedule, cancel: CancellationToken) -> Result<Output, Error> {
        let start = Instant::now();
        let future = async {
            let env = self.app.env(&row)?;
            let invoker = self
                .invokers
                .get(&row.job.kind)
                .ok_or_else(|| sc_invoke::codes::unknown_kind(row.job.kind.as_str()))?;
            invoker.invoke(&row.job, &row.input, &env, cancel).await
        };
        let result = future.await;
        let when = self.clock.now();
        let error = result
            .as_ref()
            .err()
            .map(|error| {
                serde_json::from_str(&sc_invoke::bound_error(error.clone()).to_json())
                    .map_err(codec_error)
            })
            .transpose()?;
        let written = self
            .storage
            .transaction(|tx| {
                let error = error.clone();
                Box::pin(async move {
                    if let Some(mut current) = tx
                        .get::<Schedule>(&[StorageValue::Integer(row.id.0)])
                        .await?
                    {
                        current.last_run_at = Some(when);
                        current.last_error = error;
                        tx.upsert(&current).await?;
                    }
                    Ok(())
                })
            })
            .await;
        self.app.on_result(&row, &result).await;
        self.log_result(Some((row.id, &result, start.elapsed())), None);
        written?;
        result
    }
    fn log_result(
        &self,
        run: Option<(ScheduleId, &Result<Output, Error>, Duration)>,
        failure: Option<String>,
    ) {
        let Some((log, level)) = &self.log else {
            return;
        };
        let failed = failure.is_some() || run.is_some_and(|(_, result, _)| result.is_err());
        if matches!(level, LogLevel::Off) || matches!(level, LogLevel::Errors) && !failed {
            return;
        }
        if let Some(mut event) = sc_command::observability::event(
            log.service_name().clone(),
            "cron.run",
            "invoke",
            if failed { LogError } else { Info },
            Some(if failed { "failure" } else { "success" }),
            None,
        ) {
            let fields = &mut event.fields;
            if let Some((id, result, duration)) = run {
                fields.extend([
                    ("schedule_id".into(), serde_json::json!(id.0)),
                    (
                        "outcome_kind".into(),
                        serde_json::json!(match result {
                            Ok(_) => "Ok".into(),
                            Err(error) => outcome_kind(error),
                        }),
                    ),
                    (
                        "duration_ns".into(),
                        serde_json::json!(duration.as_nanos().min(u64::MAX as u128) as u64),
                    ),
                    (
                        "output".into(),
                        serde_json::json!(result.as_ref().map(Vec::as_slice).unwrap_or(&[])),
                    ),
                ]);
                if let Err(error) = result {
                    let document = serde_json::from_str(&error.to_json()).unwrap_or_else(
                        |failure| serde_json::json!({"serialization_error": failure.to_string()}),
                    );
                    fields.insert("error".into(), document);
                }
            }
            if let Some(error) = failure {
                fields.insert("error".into(), serde_json::json!(error));
            }
            let _ = log.emit(event);
        }
    }
    pub async fn run(&self, cancel: CancellationToken) -> Result<(), Error> {
        let jobs_cancel = cancel.child_token();
        let mut tasks = JoinSet::new();
        let result = self.run_loop(&cancel, &jobs_cancel, &mut tasks).await;
        jobs_cancel.cancel();
        // Bounds only the scheduler's wait; a job that ignores cancellation keeps running.
        let drain = async { while tasks.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(DRAIN_GRACE, drain).await;
        result
    }
    async fn advance_due(&self, id: ScheduleId, now: Timestamp) -> Result<Option<Schedule>, Error> {
        self.storage
            .transaction(|tx| {
                Box::pin(async move {
                    let Some(mut row) = tx.get::<Schedule>(&[StorageValue::Integer(id.0)]).await?
                    else {
                        return Ok(None);
                    };
                    if !row.enabled || row.next_due_at > now {
                        return Ok(None);
                    }
                    row.next_due_at = due_after(&row.cron, now);
                    tx.upsert(&row).await?;
                    Ok(Some(row))
                })
            })
            .await
    }
    async fn run_loop(
        &self,
        cancel: &CancellationToken,
        jobs_cancel: &CancellationToken,
        tasks: &mut JoinSet<Result<Output, Error>>,
    ) -> Result<(), Error> {
        while !cancel.is_cancelled() {
            let now = self.clock.now();
            let mut next = now + jiff::SignedDuration::from_hours(24);
            // REQ-CRON-0110: a storage error is logged and retried a minute later.
            let log = |e: &dyn std::fmt::Display| self.log_result(None, Some(e.to_string()));
            let rows = self.storage.select(&Query::new(Filter::all())).await;
            let mut retry = rows.as_ref().map_err(|e| log(e)).is_err();
            for mut row in rows.unwrap_or_default().into_iter().filter(|r| r.enabled) {
                let due = row.next_due_at <= now;
                if due {
                    let advanced = self.advance_due(row.id, now).await;
                    retry |= advanced.as_ref().map_err(|e| log(e)).is_err();
                    let Some(advanced) = advanced.ok().flatten() else {
                        continue;
                    };
                    row = advanced;
                }
                next = next.min(row.next_due_at);
                if due && let Some(activity) = Activity::try_enter(self.active.clone(), row.id) {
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
                _ = self.clock.sleep_until(if retry { next.min(now + jiff::SignedDuration::from_mins(1)) } else { next }) => {},
                result = tasks.join_next(), if !tasks.is_empty() => {
                    match result {
                        Some(Ok(Err(error))) => self.log_result(None, Some(error.to_string())),
                        Some(Err(error)) => self.log_result(None, Some(error.to_string())),
                        _ => {},
                    }
                }
            }
        }
        Ok(())
    }
}

type Active = Arc<Mutex<HashMap<ScheduleId, usize>>>;
struct Activity {
    active: Active,
    id: ScheduleId,
}
impl Activity {
    fn enter(active: Active, id: ScheduleId) -> Self {
        let mut entries = active.lock().unwrap_or_else(PoisonError::into_inner);
        *entries.entry(id).or_default() += 1;
        drop(entries);
        Self { active, id }
    }
    fn try_enter(active: Active, id: ScheduleId) -> Option<Self> {
        let mut entries = active.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.contains_key(&id) {
            return None;
        }
        entries.insert(id, 1);
        drop(entries);
        Some(Self { active, id })
    }
}
impl Drop for Activity {
    fn drop(&mut self) {
        let mut entries = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = entries.get_mut(&self.id) {
            *count -= 1;
            if *count == 0 {
                entries.remove(&self.id);
            }
        }
    }
}

fn due_after(cron: &CronExpr, now: Timestamp) -> Timestamp {
    cron.next(now).unwrap_or(Timestamp::MAX)
}
