#![forbid(unsafe_code)]
pub mod codes;
mod doctor;
use sc_error::Error;
use sc_invoke::{Env, EnvSourceName, Invokers, Job, JobEnv, Output};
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
/// Persisted schedule. Serialization retains job environment values.
/// Use [Cron::list] for a redacted view.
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
    #[serde(default)]
    pub env: JobEnv,
    #[serde(default)]
    pub env_source: Option<String>,
    #[serde(default)]
    pub env_passthrough: Vec<String>,
}
/// A listed schedule exposes sorted environment names, never the saved values.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScheduleView {
    pub id: ScheduleId,
    pub name: String,
    pub cron: CronExpr,
    pub job: Job,
    pub input: serde_json::Value,
    pub enabled: bool,
    pub next_due_at: Timestamp,
    pub last_run_at: Option<Timestamp>,
    pub last_error: Option<serde_json::Value>,
    pub env_names: Vec<String>,
    pub env_source: Option<String>,
    pub env_passthrough: Vec<String>,
}
impl Schedule {
    fn into_view(mut self) -> ScheduleView {
        // Older rows may also carry environment values inside the job spec.
        if let Some(spec) = self.job.spec.as_object_mut() {
            spec.remove("env");
        }
        ScheduleView {
            id: self.id,
            name: self.name,
            cron: self.cron,
            job: self.job,
            input: self.input,
            enabled: self.enabled,
            next_due_at: self.next_due_at,
            last_run_at: self.last_run_at,
            last_error: self.last_error,
            env_names: self.env.names().map(str::to_owned).collect(),
            env_source: self.env_source,
            env_passthrough: self.env_passthrough,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewSchedule {
    pub name: String,
    pub cron: String,
    pub job: Job,
    pub input: serde_json::Value,
    #[serde(default)]
    pub env: JobEnv,
    #[serde(default)]
    pub env_source: Option<String>,
    #[serde(default)]
    pub env_passthrough: Vec<String>,
}
// A nested copy is accepted only when it agrees with the persisted field.
fn consume_env_field(
    spec: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    field: &impl Serialize,
) -> Result<(), Error> {
    if let Some(nested) = spec.remove(key)
        && nested != serde_json::to_value(field).map_err(codec_error)?
    {
        return Err(sc_invoke::codes::invalid_spec(format!(
            "conflicting job {key}"
        )));
    }
    Ok(())
}

enum CwdRule<'a> {
    Unspecified,
    Directory,
    WorkTree(&'a str),
}

fn cwd_rule<'a>(spec: &serde_json::Value, source: Option<&'a str>) -> CwdRule<'a> {
    match source {
        Some(name) if name != "map" => CwdRule::WorkTree(name),
        _ if spec.get("cwd").is_some_and(|cwd| !cwd.is_null()) => CwdRule::Directory,
        _ => CwdRule::Unspecified,
    }
}

async fn normalize_cwd(spec: &mut serde_json::Value, rule: CwdRule<'_>) -> Result<(), Error> {
    if !matches!(rule, CwdRule::Unspecified) {
        let require_repo = matches!(rule, CwdRule::WorkTree(_));
        let cwd = validate_cwd(spec, require_repo).await?;
        spec["cwd"] = serde_json::Value::String(cwd);
    }
    Ok(())
}

async fn validate_cwd(spec: &serde_json::Value, require_repo: bool) -> Result<String, Error> {
    let path = spec
        .get("cwd")
        .and_then(serde_json::Value::as_str)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| sc_invoke::codes::invalid_spec("cwd must be an absolute directory"))?;
    tokio::task::spawn_blocking(move || {
        let cwd = std::fs::canonicalize(path)
            .map_err(|_| sc_invoke::codes::invalid_spec("cwd does not exist"))?;
        if !cwd.is_dir() {
            return Err(sc_invoke::codes::invalid_spec("cwd is not a directory"));
        }
        if !require_repo {
            return Ok(cwd.to_string_lossy().into_owned());
        }
        let output = std::process::Command::new("git")
            .current_dir(&cwd)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .map_err(|_| sc_invoke::codes::invalid_spec("cwd is not inside a git work tree"))?;
        if !output.status.success() {
            return Err(sc_invoke::codes::invalid_spec(
                "cwd is not inside a git work tree",
            ));
        }
        let root = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let root = std::fs::canonicalize(root)
            .map_err(|_| sc_invoke::codes::invalid_spec("git work tree root is unavailable"))?;
        if !cwd.starts_with(root) {
            return Err(sc_invoke::codes::invalid_spec(
                "cwd is not inside a git work tree",
            ));
        }
        Ok(cwd.to_string_lossy().into_owned())
    })
    .await
    .map_err(|_| sc_invoke::codes::invalid_spec("cwd validation failed"))?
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

#[async_trait::async_trait]
pub trait CronApp: Send + Sync {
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
        let mut job = new.job;
        if let Some(spec) = job.spec.as_object_mut() {
            consume_env_field(spec, "env_source", &new.env_source)?;
            consume_env_field(spec, "env", &new.env)?;
            consume_env_field(spec, "env_passthrough", &new.env_passthrough)?;
        }
        let invoker = self
            .invokers
            .get(&job.kind)
            .ok_or_else(|| sc_invoke::codes::unknown_kind(job.kind.as_str()))?;
        invoker.validate(&job.spec)?;
        let rule = cwd_rule(&job.spec, new.env_source.as_deref());
        if let CwdRule::WorkTree(source) = rule {
            let name = EnvSourceName::new(source.to_owned())
                .map_err(|error| sc_invoke::codes::invalid_spec(error.to_string()))?;
            if self.invokers.env_sources().get(&name).is_none() {
                return Err(sc_invoke::codes::invalid_spec(format!(
                    "environment source `{source}` is not registered"
                )));
            }
        }
        normalize_cwd(&mut job.spec, rule).await?;
        if !(std::time::Duration::from_millis(1)..=std::time::Duration::from_secs(86400))
            .contains(&job.timeout)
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
            job,
            input: new.input,
            enabled: true,
            next_due_at,
            last_run_at: None,
            last_error: None,
            env: new.env,
            env_source: new.env_source,
            env_passthrough: new.env_passthrough,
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
    /// List schedules with environment names only, ordered by name and id.
    pub async fn list(&self) -> Result<Vec<ScheduleView>, Error> {
        Ok(self
            .rows()
            .await?
            .into_iter()
            .map(Schedule::into_view)
            .collect())
    }
    async fn rows(&self) -> Result<Vec<Schedule>, Error> {
        let mut rows = self.storage.select(&Query::new(Filter::all())).await?;
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.0.cmp(&b.id.0)));
        Ok(rows)
    }
    pub async fn remove(&self, id: &ScheduleId) -> Result<(), Error> {
        if !self.storage.delete(&[StorageValue::Integer(id.0)]).await? {
            return Err(codes::schedule_not_found(id.get()));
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
            return Err(codes::schedule_not_found(id.get()));
        }
        self.wake.notify_one();
        Ok(())
    }
    pub async fn trigger(&self, id: &ScheduleId) -> Result<Output, Error> {
        let row = self
            .storage
            .get(&[StorageValue::Integer(id.0)])
            .await?
            .ok_or_else(|| codes::schedule_not_found(id.get()))?;
        let _activity = Activity::enter(self.active.clone(), *id);
        self.invoke(row, CancellationToken::new()).await
    }
    async fn invoke(&self, row: Schedule, cancel: CancellationToken) -> Result<Output, Error> {
        let start = Instant::now();
        let future = async {
            let mut job = row.job.clone();
            let rule = cwd_rule(&job.spec, row.env_source.as_deref());
            normalize_cwd(&mut job.spec, rule).await?;
            let spec = job.spec.as_object_mut().ok_or_else(|| {
                sc_invoke::codes::invalid_spec("scheduled job spec must be an object")
            })?;
            spec.insert(
                "env_source".into(),
                serde_json::Value::String(row.env_source.as_deref().unwrap_or("map").into()),
            );
            spec.insert(
                "env".into(),
                serde_json::to_value(row.env.expose()).map_err(codec_error)?,
            );
            spec.insert(
                "env_passthrough".into(),
                serde_json::to_value(&row.env_passthrough).map_err(codec_error)?,
            );
            self.invokers
                .invoke(&job, &row.input, &Env::new(), cancel)
                .await
        };
        let result = future.await;
        let when = self.clock.now();
        let error_json = result
            .as_ref()
            .err()
            .map(|error| sc_invoke::bound_error(error.clone()).to_json());
        let written = self
            .storage
            .transaction(|tx| {
                // Handle codec errors with write failures so the run still reaches on_result.
                let error = error_json.as_deref().map(serde_json::from_str).transpose();
                Box::pin(async move {
                    let error = error.map_err(codec_error)?;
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
        written.inspect_err(|error| self.log_result(None, Some(error.to_string())))?;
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
                            Ok(_) => "Ok",
                            Err(error) => error.code().wire(),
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
        tasks: &mut JoinSet<()>,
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
                        let _ = this.invoke(row, token).await;
                    });
                }
            }
            tokio::select! {
                _ = cancel.cancelled() => return Ok(()),
                _ = self.wake.notified() => {},
                _ = self.clock.sleep_until(if retry { next.min(now + jiff::SignedDuration::from_mins(1)) } else { next }) => {},
                result = tasks.join_next(), if !tasks.is_empty() => {
                    if let Some(Err(error)) = result {
                        self.log_result(None, Some(error.to_string()));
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
