//! The engine-neutral schedule row.
use crate::{
    CronError, CronExpr, Generation, HookTarget, RunOutcome, RunTimeout, Schedule, ScheduleId,
    ScheduleName, ScheduleSpec, StoreError, StoreErrorKind, Timestamp,
};
use sc_storage::{StorageError, StorageRow, StorageValue};
use std::time::Duration;

/// Persisted schedule fields, in their storage representation.
#[derive(Clone, Debug, PartialEq)]
pub struct CronRow {
    /// Stored `id` column.
    pub id: i64,
    /// Stored `generation` column.
    pub generation: i64,
    /// Stored `name` column.
    pub name: String,
    /// Stored `expr` column.
    pub expr: String,
    /// Stored `timeout_ms` column.
    pub timeout_ms: i64,
    /// Stored `jitter_ms` column.
    pub jitter_ms: i64,
    /// Stored `payload` column.
    pub payload: String,
    /// Stored `created_at` column.
    pub created_at: String,
    /// Stored `next_run_at` column.
    pub next_run_at: Option<String>,
    /// Stored `last_run_at` column.
    pub last_run_at: Option<String>,
    /// Stored `last_outcome` column.
    pub last_outcome: Option<String>,
    /// Stored `ended_at` column.
    pub ended_at: Option<String>,
    /// Stored `stop_reason` column.
    pub stop_reason: Option<String>,
    /// Stored `enabled` column.
    pub enabled: i64,
    /// Stored `hook_kind` column.
    pub hook_kind: String,
    /// Stored `hook_module` column.
    pub hook_module: String,
    /// Stored `hook_source` column.
    pub hook_source: String,
    /// Stored `hook_environment` column.
    pub hook_environment: String,
}

/// A scan keeps raw values so one corrupt row does not hide the others.
pub(super) struct ScanRow(pub(super) Vec<StorageValue>);

impl StorageRow for ScanRow {
    const TABLE: &'static str = CronRow::TABLE;
    const COLUMNS: &'static [&'static str] = CronRow::COLUMNS;
    const KEY_COLUMNS: &'static [&'static str] = CronRow::KEY_COLUMNS;

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(self.0.clone())
    }
    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        Ok(Self(values))
    }
}

impl StorageRow for CronRow {
    const TABLE: &'static str = "sc_cron_schedule";
    const COLUMNS: &'static [&'static str] = &[
        "id",
        "generation",
        "name",
        "expr",
        "timeout_ms",
        "jitter_ms",
        "payload",
        "created_at",
        "next_run_at",
        "last_run_at",
        "last_outcome",
        "ended_at",
        "stop_reason",
        "enabled",
        "hook_kind",
        "hook_module",
        "hook_source",
        "hook_environment",
    ];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
        Ok(vec![
            StorageValue::Integer(self.id),
            StorageValue::Integer(self.generation),
            StorageValue::Text(self.name.clone()),
            StorageValue::Text(self.expr.clone()),
            StorageValue::Integer(self.timeout_ms),
            StorageValue::Integer(self.jitter_ms),
            StorageValue::Text(self.payload.clone()),
            StorageValue::Text(self.created_at.clone()),
            self.next_run_at
                .clone()
                .map_or(StorageValue::Null, StorageValue::Text),
            self.last_run_at
                .clone()
                .map_or(StorageValue::Null, StorageValue::Text),
            self.last_outcome
                .clone()
                .map_or(StorageValue::Null, StorageValue::Text),
            self.ended_at
                .clone()
                .map_or(StorageValue::Null, StorageValue::Text),
            self.stop_reason
                .clone()
                .map_or(StorageValue::Null, StorageValue::Text),
            StorageValue::Integer(self.enabled),
            StorageValue::Text(self.hook_kind.clone()),
            StorageValue::Text(self.hook_module.clone()),
            StorageValue::Text(self.hook_source.clone()),
            StorageValue::Text(self.hook_environment.clone()),
        ])
    }

    fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
        let mut values = values.into_iter();
        let row = Self {
            id: integer(values.next())?,
            generation: integer(values.next())?,
            name: text(values.next())?,
            expr: text(values.next())?,
            timeout_ms: integer(values.next())?,
            jitter_ms: integer(values.next())?,
            payload: text(values.next())?,
            created_at: text(values.next())?,
            next_run_at: optional_text(values.next())?,
            last_run_at: optional_text(values.next())?,
            last_outcome: optional_text(values.next())?,
            ended_at: optional_text(values.next())?,
            stop_reason: optional_text(values.next())?,
            enabled: integer(values.next())?,
            hook_kind: text(values.next())?,
            hook_module: text(values.next())?,
            hook_source: text(values.next())?,
            hook_environment: text(values.next())?,
        };
        if values.next().is_some() {
            return Err(invalid());
        }
        Ok(row)
    }
}

fn invalid() -> StorageError {
    StorageError::new(
        sc_storage::StorageErrorKind::Other,
        "CRON.CORRUPT_ROW",
        "invalid stored schedule row",
        false,
        "Inspect the stored schedule row.",
    )
}
fn integer(value: Option<StorageValue>) -> Result<i64, StorageError> {
    match value {
        Some(StorageValue::Integer(value)) => Ok(value),
        _ => Err(invalid()),
    }
}
fn text(value: Option<StorageValue>) -> Result<String, StorageError> {
    match value {
        Some(StorageValue::Text(value)) => Ok(value),
        _ => Err(invalid()),
    }
}
fn optional_text(value: Option<StorageValue>) -> Result<Option<String>, StorageError> {
    match value {
        Some(StorageValue::Null) => Ok(None),
        Some(StorageValue::Text(value)) => Ok(Some(value)),
        _ => Err(invalid()),
    }
}

impl CronRow {
    pub(super) fn decode_schedule(self) -> Result<Schedule, CronError> {
        let id = self.id;
        let corrupt = |what: String| -> CronError {
            StoreError::new(
                StoreErrorKind::Corrupt,
                format!("sc_cron_schedule id {id}: {what}"),
            )
            .into()
        };
        let field = |name: &str, error: CronError| corrupt(format!("{name}: {error}"));
        let stamp = |name: &str, text: &str| -> Result<Timestamp, CronError> {
            text.parse().map_err(|error| field(name, error))
        };
        let optional_stamp =
            |name: &str, text: Option<&str>| text.map(|text| stamp(name, text)).transpose();
        let duration = |value: i64, name: &str| {
            u64::try_from(value)
                .map(Duration::from_millis)
                .map_err(|_negative| corrupt(format!("{name} is negative")))
        };
        let payload = serde_json::from_str(&self.payload)
            .map_err(|error| corrupt(format!("payload is not JSON: {error}")))?;
        let last_outcome = self
            .last_outcome
            .as_deref()
            .map(|text| {
                RunOutcome::from_stored(text)
                    .ok_or_else(|| corrupt(format!("unknown outcome {text:?}")))
            })
            .transpose()?;
        let timeout = duration(self.timeout_ms, "timeout_ms")?;
        let schedule = Schedule {
            id: ScheduleId::new(
                u64::try_from(id).map_err(|_negative| corrupt("id is negative".into()))?,
            ),
            generation: u32::try_from(self.generation)
                .ok()
                .and_then(Generation::new)
                .ok_or_else(|| corrupt("generation is out of range".into()))?,
            spec: ScheduleSpec {
                name: ScheduleName::new(self.name).map_err(|error| field("name", error))?,
                expr: CronExpr::parse(&self.expr).map_err(|error| field("expr", error))?,
                timeout: RunTimeout::new(timeout).map_err(|error| field("timeout_ms", error))?,
                payload,
                environment: crate::HookEnvironment::decode(&self.hook_environment)
                    .map_err(|_| corrupt("invalid hook environment".into()))?,
                hook: HookTarget::from_stored(
                    &self.hook_kind,
                    &self.hook_module,
                    &self.hook_source,
                )
                .map_err(|error| corrupt(format!("hook: {error}")))?,
            },
            jitter: duration(self.jitter_ms, "jitter_ms")?,
            created_at: stamp("created_at", &self.created_at)?,
            next_run_at: optional_stamp("next_run_at", self.next_run_at.as_deref())?,
            last_run_at: optional_stamp("last_run_at", self.last_run_at.as_deref())?,
            last_outcome,
            ended_at: optional_stamp("ended_at", self.ended_at.as_deref())?,
            stop_reason: self.stop_reason,
            enabled: match self.enabled {
                0 => false,
                1 => true,
                other => return Err(corrupt(format!("enabled is {other}, not 0 or 1"))),
            },
        };
        schedule
            .spec
            .validate_environment()
            .map_err(|_| corrupt("invalid hook environment pairing".into()))?;
        Ok(schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_codec_preserves_column_order_and_nullable_values() {
        let row = CronRow {
            id: 1,
            generation: 2,
            name: "job".into(),
            expr: "* * * * *".into(),
            timeout_ms: 1000,
            jitter_ms: 0,
            payload: "{}".into(),
            created_at: "created".into(),
            next_run_at: Some("next".into()),
            last_run_at: None,
            last_outcome: None,
            ended_at: None,
            stop_reason: None,
            enabled: 1,
            hook_kind: "rust".into(),
            hook_module: String::new(),
            hook_source: String::new(),
            hook_environment: "{}".into(),
        };
        let encoded = row.encode().expect("encode");
        assert_eq!(encoded.len(), CronRow::COLUMNS.len());
        assert_eq!(CronRow::decode(encoded).expect("decode"), row);
        assert!(CronRow::decode(vec![StorageValue::Integer(1)]).is_err());
    }
}
