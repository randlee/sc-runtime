use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(feature = "schema")]
use utoipa::ToSchema;

/// Adds a cron schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CronAdd {
    /// The schedule name.
    #[cfg_attr(feature = "cli", arg(long))]
    pub name: String,
    /// Cron expression interpreted in UTC.
    #[cfg_attr(feature = "cli", arg(long))]
    pub cron: String,
    /// Invoker configuration.
    #[cfg_attr(feature = "cli", command(flatten))]
    pub job: CronJob,
    /// JSON passed to the invoker.
    #[cfg_attr(feature = "cli", arg(long = "input-json", value_parser = parse_json::<Value>, default_value = "{}"))]
    pub input: Value,
}

/// The invoker selected by a cron schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CronJob {
    /// Invoker kind.
    #[cfg_attr(feature = "cli", arg(long))]
    pub kind: String,
    /// JSON describing the job for that kind.
    #[cfg_attr(feature = "cli", arg(long = "spec-json", value_parser = parse_json::<Value>))]
    pub spec: Value,
    /// Maximum runtime of one invocation.
    #[cfg_attr(feature = "cli", arg(long = "timeout-ms", value_parser = parse_timeout, default_value = "60000"))]
    pub timeout: CronTimeout,
}

/// A duration matching the serialized standard-library duration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct CronTimeout {
    /// Whole seconds.
    pub secs: u64,
    /// Fractional nanoseconds.
    pub nanos: u32,
}

/// Identifies the schedule to remove, enable, disable, or trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CronId {
    /// Identifier returned when the schedule was added.
    #[cfg_attr(feature = "cli", arg(long))]
    pub id: i64,
}

/// Lists the daemon's cron schedules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct CronList {}

/// The identifier assigned to a newly added schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct CronScheduleId {
    /// Identifier of the new schedule.
    pub id: i64,
}

/// Values emitted by the triggered invocation, in emission order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CronOutput(pub Vec<Value>);

#[cfg(feature = "schema")]
impl utoipa::PartialSchema for CronOutput {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::ArrayBuilder::new()
            .items(<Value as utoipa::PartialSchema>::schema())
            .description(Some(
                "Values emitted by the triggered invocation, in emission order.",
            ))
            .into()
    }
}

#[cfg(feature = "schema")]
impl ToSchema for CronOutput {}

/// A configured cron schedule and its execution status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct CronSchedule {
    /// Identifier of the schedule.
    pub id: i64,
    /// Name supplied on creation.
    pub name: String,
    /// Cron expression interpreted in UTC.
    pub cron: String,
    /// Invoker configuration.
    pub job: CronJob,
    /// JSON supplied to the invocation.
    pub input: Value,
    /// Whether automatic execution is enabled.
    pub enabled: bool,
    /// Scheduled next invocation as an RFC 3339 timestamp.
    pub next_due_at: String,
    /// Most recent invocation as an RFC 3339 timestamp, if it ran.
    pub last_run_at: Option<String>,
    /// Failure of the latest invocation, if it failed.
    pub last_error: Option<CronInvokeError>,
}

/// An invocation failure stored with a cron schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct CronInvokeError {
    /// Machine-readable failure category.
    pub kind: CronInvokeErrorKind,
    /// Explanation of the failure.
    pub message: String,
}

/// Wire representation of an invoker error category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub enum CronInvokeErrorKind {
    /// Job specification is invalid.
    InvalidSpec,
    /// No invoker is registered for the kind.
    UnknownKind,
    /// The kind is already registered.
    DuplicateKind,
    /// The job process could not be started.
    SpawnFailed,
    /// The process reported an unsuccessful exit.
    Exited {
        /// Exit code, when available.
        code: Option<i32>,
    },
    /// An emitted item was invalid.
    BadOutput {
        /// Index of the invalid item.
        item: usize,
    },
    /// The invocation panicked.
    Panicked,
    /// The invocation exceeded its time limit.
    TimedOut,
    /// The invocation was cancelled.
    Cancelled,
}

#[cfg(feature = "cli")]
fn parse_json<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, String> {
    serde_json::from_str(value).map_err(|error| error.to_string())
}

#[cfg(feature = "cli")]
fn parse_timeout(value: &str) -> Result<CronTimeout, std::num::ParseIntError> {
    let duration = std::time::Duration::from_millis(value.parse()?);
    Ok(CronTimeout {
        secs: duration.as_secs(),
        nanos: duration.subsec_nanos(),
    })
}
