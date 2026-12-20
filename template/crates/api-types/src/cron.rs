use std::time::Duration;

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
    /// Fractional nanoseconds, below one billion.
    pub nanos: u32,
}

impl From<Duration> for CronTimeout {
    fn from(duration: Duration) -> Self {
        Self {
            secs: duration.as_secs(),
            nanos: duration.subsec_nanos(),
        }
    }
}

impl TryFrom<CronTimeout> for Duration {
    type Error = &'static str;

    fn try_from(value: CronTimeout) -> Result<Self, Self::Error> {
        if value.nanos >= 1_000_000_000 {
            return Err("job timeout nanoseconds must be less than one billion");
        }
        Ok(Self::new(value.secs, value.nanos))
    }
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
    pub kind: String,
    /// Explanation of the failure.
    pub message: String,
}

#[cfg(feature = "cli")]
fn parse_json<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, String> {
    serde_json::from_str(value).map_err(|error| error.to_string())
}

#[cfg(feature = "cli")]
fn parse_timeout(value: &str) -> Result<CronTimeout, std::num::ParseIntError> {
    Ok(Duration::from_millis(value.parse()?).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cron_timeout_preserves_duration_and_rejects_noncanonical_nanos() {
        let duration = Duration::new(u64::MAX, 999_999_999);
        assert_eq!(
            Duration::try_from(CronTimeout::from(duration)),
            Ok(duration)
        );
        assert!(
            Duration::try_from(CronTimeout {
                secs: 0,
                nanos: 1_000_000_000
            })
            .is_err()
        );
    }

    #[cfg(feature = "cli")]
    #[test]
    fn cron_add_keeps_0_6_flags() {
        use clap::Args;

        let mut command = CronAdd::augment_args(clap::Command::new("add"));
        command.build();
        let mut flags: Vec<_> = command
            .get_arguments()
            .filter_map(|arg| {
                let flag = arg.get_long().filter(|flag| *flag != "help")?;
                Some((flag, arg.get_default_values()))
            })
            .collect();
        flags.sort_unstable_by_key(|(flag, _)| *flag);
        assert_eq!(
            flags,
            [
                ("cron", &[][..]),
                ("input-json", &[clap::builder::OsStr::from("{}")]),
                ("kind", &[]),
                ("name", &[]),
                ("spec-json", &[]),
                ("timeout-ms", &[clap::builder::OsStr::from("60000")]),
            ]
        );
    }
}
