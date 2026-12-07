#![forbid(unsafe_code)]
use sc_invoke::{Env, InvokeError, Job, Output};
use sc_storage::{StorageError, StorageErrorKind, StorageRow, StorageValue};
use serde::{Deserialize, Serialize};
use std::{str::FromStr, sync::Arc};
pub type Timestamp = chrono::DateTime<chrono::Utc>;

#[derive(Clone, Debug)]
pub struct CronExpr(String, cron::Schedule);
impl CronExpr {
    pub fn parse(s: &str) -> Result<Self, CronError> {
        let special = matches!(s, "@hourly" | "@daily" | "@weekly" | "@monthly" | "@yearly");
        if !special && !matches!(s.split_whitespace().count(), 6 | 7) {
            return Err(CronError::InvalidCron(s.into()));
        }
        cron::Schedule::from_str(s)
            .map(|x| Self(s.into(), x))
            .map_err(|_| CronError::InvalidCron(s.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    fn next(&self, after: Timestamp) -> Option<Timestamp> {
        self.1.after(&after).next()
    }
}
impl Serialize for CronExpr {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
impl<'de> Deserialize<'de> for CronExpr {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?)
            .map_err(|e| serde::de::Error::custom(format!("{e:?}")))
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
    pub last_error: Option<InvokeError>,
}
pub struct NewSchedule {
    pub name: String,
    pub cron: String,
    pub job: Job,
    pub input: serde_json::Value,
}
#[derive(Debug)]
pub enum CronError {
    InvalidCron(String),
    Invoke(InvokeError),
    NotFound(ScheduleId),
    Storage(StorageError),
    LimitReached { limit: u64 },
}
impl From<StorageError> for CronError {
    fn from(e: StorageError) -> Self {
        Self::Storage(e)
    }
}
impl From<InvokeError> for CronError {
    fn from(e: InvokeError) -> Self {
        Self::Invoke(e)
    }
}
impl StorageRow for Schedule {
    const TABLE: &'static str = "scratch_schedules";
    const COLUMNS: &'static [&'static str] = &["id", "name", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(self.id.0),
            StorageValue::Text(self.name.clone()),
            StorageValue::Text(serde_json::to_string(self).map_err(codec_error)?),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [
                StorageValue::Integer(id),
                StorageValue::Text(name),
                StorageValue::Text(body),
            ] => {
                let row: Self = serde_json::from_str(body).map_err(codec_error)?;
                if row.id.0 == *id && row.name == *name {
                    Ok(row)
                } else {
                    Err(codec_error("row key mismatch"))
                }
            }
            _ => Err(codec_error("invalid schedule row")),
        }
    }
}
fn codec_error(e: impl std::fmt::Display) -> StorageError {
    StorageError::new(
        StorageErrorKind::SchemaMismatch,
        "CRON.ROW",
        e.to_string(),
        false,
        "Check schedule schema.",
    )
}
// Current Storage::write cannot return an adapter-generated key. This private
// sequence is an explicit stand-in cost, removed when Writer::insert supplies it.
struct IdSequence(i64);
impl StorageRow for IdSequence {
    const TABLE: &'static str = "scratch_cron_sequence";
    const COLUMNS: &'static [&'static str] = &["key", "next_id"];
    const KEY_COLUMNS: &'static [&'static str] = &["key"];
    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(1),
            StorageValue::Integer(self.0),
        ])
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        match values.as_slice() {
            [StorageValue::Integer(1), StorageValue::Integer(next)] if *next > 0 => Ok(Self(*next)),
            _ => Err(codec_error("invalid sequence row")),
        }
    }
}
#[async_trait::async_trait]
pub trait CronApp: Send + Sync {
    fn env(&self, schedule: &Schedule) -> Result<Env, InvokeError>;
    async fn on_result(&self, schedule: &Schedule, result: &Result<Output, InvokeError>);
}
#[derive(Clone, Copy)]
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
        chrono::Utc::now()
    }
    async fn sleep_until(&self, t: Timestamp) {
        let duration = (t - self.now()).to_std().unwrap_or_default();
        tokio::time::sleep(duration).await;
    }
}
#[path = "async/mod.rs"]
mod implementation;
pub use implementation::Cron;
#[cfg(test)]
mod tests;

fn invoke_error(kind: sc_invoke::ErrorKind, message: &str) -> InvokeError {
    let mut end = message.len().min(4096);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    InvokeError {
        kind,
        message: message[..end].to_owned(),
    }
}
