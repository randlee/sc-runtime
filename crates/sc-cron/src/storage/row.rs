//! The engine-neutral schedule row.
use sc_storage::{StorageError, StorageRow, StorageValue};

/// Persisted schedule fields, in their storage representation.
#[derive(Clone, PartialEq)]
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
    /// Stored `last_occurrence_at` column.
    pub last_occurrence_at: Option<String>,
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

impl std::fmt::Debug for CronRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CronRow")
            .field("id", &self.id)
            .field("generation", &self.generation)
            .finish_non_exhaustive()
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
        "last_occurrence_at",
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
            self.last_occurrence_at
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
            last_occurrence_at: optional_text(values.next())?,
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
        sc_storage::StorageErrorKind::SchemaMismatch,
        "CRON.UNREADABLE_COLUMN",
        "schedule table contains unreadable columns",
        false,
        "Recreate the incompatible schedule table after preserving needed data.",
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
            last_occurrence_at: None,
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
        let mut missing_occurrence = encoded.clone();
        missing_occurrence.remove(
            CronRow::COLUMNS
                .iter()
                .position(|name| *name == "last_occurrence_at")
                .expect("occurrence column"),
        );
        assert!(CronRow::decode(missing_occurrence).is_err());
        assert_eq!(CronRow::decode(encoded).expect("decode"), row);
        assert!(CronRow::decode(vec![StorageValue::Integer(1)]).is_err());
        let mut sensitive = row;
        sensitive.payload = "PAYLOAD_CANARY".into();
        sensitive.hook_source = "SOURCE_CANARY".into();
        sensitive.hook_environment =
            r#"{"variables":{"KEY":{"set":"VALUE_CANARY"},"REF":{"reference":"LOCATOR_CANARY"}}}"#
                .into();
        let debug = format!("{sensitive:?}");
        assert!(debug.contains("id: 1") && debug.contains("generation: 2"));
        for secret in [
            "PAYLOAD_CANARY",
            "SOURCE_CANARY",
            "VALUE_CANARY",
            "LOCATOR_CANARY",
        ] {
            assert!(!debug.contains(secret), "{debug}");
        }
    }
}
