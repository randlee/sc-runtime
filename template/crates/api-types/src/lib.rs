//! Widget documents shared by the service and its adapters.

use std::fmt;

mod cron;
pub use cron::{
    CronAdd, CronId, CronInvokeError, CronInvokeErrorKind, CronJob, CronList, CronOutput,
    CronSchedule, CronScheduleId, CronTimeout,
};

use serde::{Deserialize, Serialize};
#[cfg(feature = "schema")]
use utoipa::ToSchema;

/// Maximum accepted widget-name length, in bytes.
pub const MAX_WIDGET_NAME_LEN: usize = 256;

/// Maximum accepted widget-id length, in bytes.
pub const MAX_WIDGET_ID_LEN: usize = 64;

/// Name of the `widget.create` operation.
pub const WIDGET_CREATE: sc_command::OpName = op("widget.create");

/// Name of the `widget.get` operation.
pub const WIDGET_GET: sc_command::OpName = op("widget.get");

/// Name of the `widget.delete` operation.
pub const WIDGET_DELETE: sc_command::OpName = op("widget.delete");

/// Name of the `delete.row` operation.
pub const DELETE_ROW: sc_command::OpName = op("delete.row");

/// Name of the `cron.add` operation.
pub const CRON_ADD: sc_command::OpName = op("cron.add");

/// Name of the `cron.list` operation.
pub const CRON_LIST: sc_command::OpName = op("cron.list");

/// Name of the `cron.remove` operation.
pub const CRON_REMOVE: sc_command::OpName = op("cron.remove");

/// Name of the `cron.enable` operation.
pub const CRON_ENABLE: sc_command::OpName = op("cron.enable");

/// Name of the `cron.disable` operation.
pub const CRON_DISABLE: sc_command::OpName = op("cron.disable");

/// Name of the `cron.trigger` operation.
pub const CRON_TRIGGER: sc_command::OpName = op("cron.trigger");

const fn op(name: &'static str) -> sc_command::OpName {
    match sc_command::OpName::new(name) {
        Some(name) => name,
        None => panic!("invalid operation name"),
    }
}

/// Body of `widget.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CreateWidget {
    /// Caller-supplied widget name. Blank names are rejected by the service.
    ///
    /// Names longer than [`MAX_WIDGET_NAME_LEN`] bytes are rejected at this
    /// type before the service runs.
    #[cfg_attr(feature = "cli", arg(long))]
    pub name: WidgetName,
}

/// Body of `widget.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct GetWidget {
    /// Identifier returned by `widget.create`.
    #[cfg_attr(feature = "cli", arg(long))]
    pub id: WidgetId,
}

/// Body of `widget.delete`. It calls the same delete as [`DeleteRow`] on `widgets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct DeleteWidget {
    /// Identifier returned by `widget.create`.
    #[cfg_attr(feature = "cli", arg(long))]
    pub id: WidgetId,
}

/// Body of `delete row <table> <id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct DeleteRow {
    /// Table name. The example store accepts `widgets`.
    pub table: String,
    /// Row id.
    pub id: String,
}

/// Row a delete command removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct DeletedRow {
    /// Table the command addressed.
    pub table: String,
    /// Id the command addressed.
    pub id: String,
}

/// One stored widget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct Widget {
    /// Stable identifier assigned by the store.
    pub id: WidgetId,
    /// Name stored for this widget.
    pub name: WidgetName,
}

const BLANK_NAME: &str = "name is empty or only whitespace";

/// Validated widget name. At most [`MAX_WIDGET_NAME_LEN`] bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema, ToSchema),
    schemars(extend("maxLength" = 256)),
    schema(value_type = String, description = "At most 256 bytes")
)]
pub struct WidgetName(String);

impl WidgetName {
    /// Parses a widget name.
    ///
    /// # Errors
    ///
    /// Returns a static message when `raw` is longer than [`MAX_WIDGET_NAME_LEN`]
    /// bytes. Empty and whitespace-only names parse; the service rejects those.
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        if raw.len() > MAX_WIDGET_NAME_LEN {
            return Err("widget name is longer than 256 bytes");
        }
        Ok(Self(raw.to_owned()))
    }

    /// Checks that the name can be used to create a widget.
    ///
    /// # Errors
    ///
    /// Returns the shared validation message for an empty or whitespace-only name.
    pub fn validate_nonempty(&self) -> Result<(), &'static str> {
        if self.0.trim().is_empty() {
            return Err(BLANK_NAME);
        }
        Ok(())
    }

    /// Returns the name text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for WidgetName {
    type Err = &'static str;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let name = Self::parse(raw)?;
        name.validate_nonempty()?;
        Ok(name)
    }
}

impl fmt::Display for WidgetName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for WidgetName {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<WidgetName> for String {
    fn from(value: WidgetName) -> Self {
        value.0
    }
}

/// Validated widget identifier.
///
/// Ids are 1 to [`MAX_WIDGET_ID_LEN`] ASCII letters, digits, hyphens, or
/// underscores. The store assigns 32 hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema, ToSchema),
    schemars(extend("maxLength" = 64, "minLength" = 1)),
    schema(value_type = String, pattern = "^[A-Za-z0-9_-]{1,64}$")
)]
pub struct WidgetId(String);

impl WidgetId {
    /// Parses a widget id.
    ///
    /// # Errors
    ///
    /// Returns a static message when `raw` is empty, longer than
    /// [`MAX_WIDGET_ID_LEN`] bytes, or outside the id alphabet.
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        if raw.is_empty() || raw.len() > MAX_WIDGET_ID_LEN || !raw.bytes().all(is_id_byte) {
            return Err("widget id must be 1-64 ascii letters, digits, hyphens, or underscores");
        }
        Ok(Self(raw.to_owned()))
    }

    /// Returns the id text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for WidgetId {
    type Err = &'static str;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl fmt::Display for WidgetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for WidgetId {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<WidgetId> for String {
    fn from(value: WidgetId) -> Self {
        value.0
    }
}

fn is_id_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

/// Encodes a request validation failure with the common input error code.
pub fn input_error(cause: &str) -> sc_command::OpError {
    let error = sc_command::OpError::from_code(
        sc_command::ErrorKind::InvalidInput,
        sc_command::CODE_INPUT_INVALID,
        cause,
    );
    if cause == BLANK_NAME {
        return error
            .with_details(serde_json::json!({"cause": cause}))
            .with_suggestion("send a non-empty name");
    }
    error
}

/// Formats a stable code, cause, and recovery for an agent-facing error.
#[must_use]
pub fn agent_line(code: &str, cause: impl fmt::Display, recovery: &str) -> String {
    format!("{code} {cause} — {recovery}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_constants_are_dotted_and_unique() {
        assert_eq!(
            [
                WIDGET_CREATE,
                WIDGET_GET,
                WIDGET_DELETE,
                DELETE_ROW,
                CRON_ADD,
                CRON_LIST,
                CRON_REMOVE,
                CRON_ENABLE,
                CRON_DISABLE,
                CRON_TRIGGER
            ]
            .map(sc_command::OpName::as_str),
            [
                "widget.create",
                "widget.get",
                "widget.delete",
                "delete.row",
                "cron.add",
                "cron.list",
                "cron.remove",
                "cron.enable",
                "cron.disable",
                "cron.trigger"
            ],
        );
    }

    #[test]
    fn widget_id_rejects_oversize_blank_and_odd_bytes() {
        assert!(WidgetId::parse("").is_err());
        assert!(WidgetId::parse(&"a".repeat(MAX_WIDGET_ID_LEN + 1)).is_err());
        assert!(WidgetId::parse("has space").is_err());
        assert!(WidgetId::parse("missing-widget-id").is_ok());
        let parsed = WidgetId::parse("abc").expect("id");
        let encoded = serde_json::to_string(&parsed).expect("json");
        assert_eq!(encoded, "\"abc\"");
        assert!(serde_json::from_str::<WidgetId>(&format!("\"{}\"", "b".repeat(65))).is_err());
    }

    #[test]
    fn widget_name_rejects_oversize_and_keeps_blank() {
        assert!(WidgetName::parse(" ").is_ok());
        assert!(WidgetName::parse(&"n".repeat(MAX_WIDGET_NAME_LEN + 1)).is_err());
        assert!(serde_json::from_str::<WidgetName>(&format!("\"{}\"", "n".repeat(257))).is_err());
    }
}

#[cfg(all(test, feature = "cli", feature = "schema"))]
mod description_tests {
    use super::*;
    use clap::Args;
    use serde_json::Value;
    use utoipa::PartialSchema;

    #[derive(Serialize, Deserialize, schemars::JsonSchema, utoipa::ToSchema, Args)]
    struct Probe {
        /// Visible on all surfaces.
        #[arg(long)]
        shared: String,
        /// Visible in the published schemas.
        #[arg(skip)]
        cli_hidden: String,
        /// Visible only in CLI help.
        #[serde(skip)]
        #[schemars(skip)]
        #[arg(long)]
        internal: String,
    }

    #[test]
    fn skipped_field_is_absent_from_each_surface() {
        let help = Probe::augment_args(clap::Command::new("probe"))
            .render_long_help()
            .to_string();
        assert!(help.contains("--shared"));
        assert!(help.contains("--internal"));
        assert!(!help.contains("cli-hidden"));
        for schema in [
            schemars::schema_for!(Probe).to_value(),
            serde_json::to_value(Probe::schema()).unwrap(),
        ] {
            assert!(schema["properties"].get("shared").is_some());
            assert!(schema["properties"].get("cli_hidden").is_some());
            assert!(schema["properties"].get("internal").is_none());
        }
    }

    #[test]
    fn every_schema_has_descriptions() {
        fn check(schema: &Value) {
            assert!(
                schema["description"]
                    .as_str()
                    .is_some_and(|text| !text.is_empty()),
                "{schema}"
            );
            if let Some(properties) = schema["properties"].as_object() {
                for (name, property) in properties {
                    assert!(
                        property["description"]
                            .as_str()
                            .is_some_and(|text| !text.is_empty()),
                        "{name}"
                    );
                }
            }
            if let Some(definitions) = schema["$defs"].as_object() {
                for definition in definitions.values() {
                    check(definition);
                }
            }
        }
        for schema in [
            schemars::schema_for!(CreateWidget),
            schemars::schema_for!(GetWidget),
            schemars::schema_for!(DeleteWidget),
            schemars::schema_for!(DeleteRow),
            schemars::schema_for!(DeletedRow),
            schemars::schema_for!(Widget),
            schemars::schema_for!(WidgetName),
            schemars::schema_for!(WidgetId),
            schemars::schema_for!(CronAdd),
            schemars::schema_for!(CronJob),
            schemars::schema_for!(CronTimeout),
            schemars::schema_for!(CronId),
            schemars::schema_for!(CronList),
            schemars::schema_for!(CronScheduleId),
            schemars::schema_for!(CronOutput),
            schemars::schema_for!(CronSchedule),
            schemars::schema_for!(CronInvokeError),
        ] {
            check(&schema.to_value());
        }
    }
}
