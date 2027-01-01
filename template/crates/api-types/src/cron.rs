use std::collections::BTreeMap;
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
    #[cfg_attr(feature = "schema", schema(value_type = CronTimeout))]
    pub timeout: Duration,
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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema, ToSchema))]
pub struct CronOutput(pub Vec<Value>);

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
    /// Selected environment source, when configured.
    pub env_source: Option<String>,
    /// Names inherited from the daemon environment.
    pub env_passthrough: Vec<String>,
    /// Saved environment variable names with redacted values.
    pub env: BTreeMap<String, String>,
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
fn parse_timeout(value: &str) -> Result<Duration, std::num::ParseIntError> {
    Ok(Duration::from_millis(value.parse()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "schema")]
    #[test]
    fn derived_cron_output_preserves_the_openapi_schema() {
        let previous: utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> =
            utoipa::openapi::schema::ArrayBuilder::new()
                .items(<Value as utoipa::PartialSchema>::schema())
                .description(Some(
                    "Values emitted by the triggered invocation, in emission order.",
                ))
                .into();
        assert_eq!(
            serde_json::to_value(<CronOutput as utoipa::PartialSchema>::schema()).unwrap(),
            serde_json::to_value(previous).unwrap(),
        );
    }

    #[test]
    fn cron_timeout_uses_standard_duration_serialization() {
        for (secs, nanos, expected) in [
            (u64::MAX, 999_999_999, Duration::new(u64::MAX, 999_999_999)),
            (0, 1_000_000_000, Duration::from_secs(1)),
        ] {
            let job: CronJob = serde_json::from_value(serde_json::json!({
                "kind": "process", "spec": {}, "timeout": {"secs": secs, "nanos": nanos}
            }))
            .unwrap();
            assert_eq!(job.timeout, expected);
            assert_eq!(
                serde_json::to_value(job).unwrap()["timeout"],
                serde_json::to_value(expected).unwrap()
            );
        }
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
