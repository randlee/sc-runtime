//! Widget documents shared by the service and its adapters.

use std::fmt;

#[cfg(feature = "scripts")]
pub mod scripts;

mod cron;
pub use cron::{
    CronAdd, CronId, CronInvokeError, CronJob, CronList, CronOutput, CronSchedule, CronScheduleId,
    CronTimeout,
};

use serde::{Deserialize, Serialize};
#[cfg(feature = "schema")]
use utoipa::ToSchema;

/// Maximum accepted widget-name length, in bytes.
pub const MAX_WIDGET_NAME_LEN: usize = 256;

/// Maximum accepted widget-id length, in bytes.
pub const MAX_WIDGET_ID_LEN: usize = 64;

/// Name of the `widget.create` operation.
pub const WIDGET_CREATE: sc_command::OpName = sc_command::OpName::new("widget.create").unwrap();

/// Name of the `widget.get` operation.
pub const WIDGET_GET: sc_command::OpName = sc_command::OpName::new("widget.get").unwrap();

/// Name of the `widget.delete` operation.
pub const WIDGET_DELETE: sc_command::OpName = sc_command::OpName::new("widget.delete").unwrap();

/// Name of the `delete.row` operation.
pub const DELETE_ROW: sc_command::OpName = sc_command::OpName::new("delete.row").unwrap();

/// Name of the `cron.add` operation.
pub const CRON_ADD: sc_command::OpName = sc_command::OpName::new("cron.add").unwrap();

/// Name of the `cron.list` operation.
pub const CRON_LIST: sc_command::OpName = sc_command::OpName::new("cron.list").unwrap();

/// Name of the `cron.remove` operation.
pub const CRON_REMOVE: sc_command::OpName = sc_command::OpName::new("cron.remove").unwrap();

/// Name of the `cron.enable` operation.
pub const CRON_ENABLE: sc_command::OpName = sc_command::OpName::new("cron.enable").unwrap();

/// Name of the `cron.disable` operation.
pub const CRON_DISABLE: sc_command::OpName = sc_command::OpName::new("cron.disable").unwrap();

/// Name of the `cron.trigger` operation.
pub const CRON_TRIGGER: sc_command::OpName = sc_command::OpName::new("cron.trigger").unwrap();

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

/// A widget name failed validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetNameError {
    /// The name is empty or whitespace only.
    Blank,
    /// The name exceeds the byte limit.
    TooLong,
}

impl fmt::Display for WidgetNameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => formatter.write_str("name is empty or only whitespace"),
            Self::TooLong => write!(
                formatter,
                "widget name is longer than {MAX_WIDGET_NAME_LEN} bytes"
            ),
        }
    }
}

impl std::error::Error for WidgetNameError {}

impl From<WidgetNameError> for sc_error::Error {
    fn from(error: WidgetNameError) -> Self {
        let cause = error.to_string();
        let envelope = input_error(&cause);
        match error {
            WidgetNameError::Blank => envelope
                .with_field("cause", cause)
                .with_hint("send a non-empty name"),
            WidgetNameError::TooLong => envelope,
        }
    }
}

/// Validated widget name. At most [`MAX_WIDGET_NAME_LEN`] bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema, ToSchema),
    schemars(extend("maxLength" = MAX_WIDGET_NAME_LEN)),
    schema(value_type = String, description = format!("At most {MAX_WIDGET_NAME_LEN} bytes"))
)]
pub struct WidgetName(String);

impl WidgetName {
    /// Parses a widget name.
    ///
    /// # Errors
    ///
    /// Rejects blank names and names over the byte limit. Serde and
    /// `TryFrom<String>` accept blank names so all request surfaces can
    /// return the same error from the service.
    pub fn parse(raw: &str) -> Result<Self, WidgetNameError> {
        if raw.trim().is_empty() {
            return Err(WidgetNameError::Blank);
        }
        Self::try_from(raw.to_owned())
    }

    /// Returns the name text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for WidgetName {
    type Err = WidgetNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::try_from(raw.to_owned())
    }
}

impl fmt::Display for WidgetName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for WidgetName {
    type Error = WidgetNameError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() > MAX_WIDGET_NAME_LEN {
            return Err(WidgetNameError::TooLong);
        }
        Ok(Self(value))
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
// The pattern's 64 is MAX_WIDGET_ID_LEN; this attribute requires a literal.
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema, ToSchema),
    schemars(extend("maxLength" = MAX_WIDGET_ID_LEN, "minLength" = 1)),
    schema(value_type = String, pattern = "^[A-Za-z0-9_-]{1,64}$", description = format!("At most {MAX_WIDGET_ID_LEN} bytes"))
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
            // The static message's 64 is MAX_WIDGET_ID_LEN.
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
pub fn input_error(cause: &str) -> sc_error::Error {
    sc_command::codes::input_invalid(cause)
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
    fn blank_name_retains_the_cause_and_recovery_hint() {
        let error = sc_error::Error::from(WidgetNameError::Blank);
        let document: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();
        assert_eq!(error.code(), sc_command::codes::INPUT_INVALID);
        assert_eq!(
            document["details"]["cause"],
            WidgetNameError::Blank.to_string()
        );
        assert!(
            error
                .fields()
                .hints
                .iter()
                .any(|hint| hint == "send a non-empty name")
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

    #[cfg(feature = "schema")]
    #[test]
    fn widget_schema_limits_and_error_text_match_constants() {
        use utoipa::PartialSchema;
        let name = serde_json::to_value(WidgetName::schema()).unwrap();
        let id = serde_json::to_value(WidgetId::schema()).unwrap();
        assert_eq!(
            name["description"],
            format!("At most {MAX_WIDGET_NAME_LEN} bytes")
        );
        assert_eq!(
            id["pattern"],
            format!(
                "^[A-Za-z0-9_-]{open}1,{MAX_WIDGET_ID_LEN}{close}$",
                open = '{',
                close = '}'
            )
        );
        assert_eq!(
            WidgetNameError::TooLong.to_string(),
            format!("widget name is longer than {MAX_WIDGET_NAME_LEN} bytes")
        );
        assert_eq!(
            WidgetId::parse("").unwrap_err(),
            format!(
                "widget id must be 1-{MAX_WIDGET_ID_LEN} ascii letters, digits, hyphens, or underscores"
            )
        );
        assert_eq!(
            schemars::schema_for!(WidgetName).to_value()["maxLength"],
            MAX_WIDGET_NAME_LEN
        );
        assert_eq!(
            schemars::schema_for!(WidgetId).to_value()["maxLength"],
            MAX_WIDGET_ID_LEN
        );
    }

    #[test]
    fn widget_name_validates_create_but_decodes_existing_names() {
        assert_eq!(WidgetName::parse(" "), Err(WidgetNameError::Blank));
        assert_eq!(
            WidgetName::parse(&"n".repeat(MAX_WIDGET_NAME_LEN + 1)),
            Err(WidgetNameError::TooLong)
        );
        assert_eq!(WidgetName::try_from(" ".to_owned()).unwrap().as_str(), " ");
        assert_eq!(
            serde_json::from_str::<WidgetName>(r#"" ""#)
                .unwrap()
                .as_str(),
            " "
        );
        assert!(serde_json::from_str::<WidgetName>(&format!("\"{}\"", "n".repeat(257))).is_err());
    }
}

#[cfg(all(test, feature = "cli", feature = "schema"))]
mod description_tests {
    use clap::Args;
    use serde::{Deserialize, Serialize};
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
}
