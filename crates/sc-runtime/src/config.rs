//! Daemon settings the application loads before [`crate::Daemon::builder`].

use std::ffi::OsString;
use std::time::Duration;

use sc_transport::TransportConfig;
use serde::{Deserialize, Deserializer};

/// Request, body, and shutdown limits applied by the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct ServeLimits {
    #[serde(
        default = "default_request_timeout",
        deserialize_with = "deserialize_request_timeout"
    )]
    pub request_timeout: Duration,
    #[serde(
        default = "default_drain_timeout",
        deserialize_with = "deserialize_drain_timeout"
    )]
    pub drain_timeout: Duration,
    #[serde(default = "default_body_limit_bytes")]
    pub body_limit_bytes: usize,
}

impl Default for ServeLimits {
    fn default() -> Self {
        Self {
            request_timeout: default_request_timeout(),
            drain_timeout: default_drain_timeout(),
            body_limit_bytes: default_body_limit_bytes(),
        }
    }
}

fn default_request_timeout() -> Duration {
    Duration::from_secs(30)
}
fn default_drain_timeout() -> Duration {
    Duration::from_secs(30)
}
fn default_body_limit_bytes() -> usize {
    2 * 1024 * 1024
}

fn deserialize_request_timeout<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_duration(deserializer, "request_timeout")
}

fn deserialize_drain_timeout<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_duration(deserializer, "drain_timeout")
}

fn deserialize_duration<'de, D>(deserializer: D, field: &str) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    parse_duration(&value).ok_or_else(|| {
        serde::de::Error::custom(format!(
            "invalid {field} duration value {value:?}; expected an integer followed by s, ms, or m within the runtime clock range"
        ))
    })
}

fn parse_duration(value: &str) -> Option<Duration> {
    let (number, unit) = if let Some(number) = value.strip_suffix("ms") {
        (number, "ms")
    } else if let Some(number) = value.strip_suffix('s') {
        (number, "s")
    } else {
        (value.strip_suffix('m')?, "m")
    };
    let number: u64 = number.parse().ok()?;
    let duration = match unit {
        "ms" => Duration::from_millis(number),
        "s" => Duration::from_secs(number),
        "m" => Duration::from_secs(number.checked_mul(60)?),
        _ => return None,
    };
    std::time::Instant::now().checked_add(duration)?;
    Some(duration)
}

/// Settings `run` reads. The application loads this value. This crate does not.
///
/// [`transport`](Self::transport) is the `sc-transport` configuration, embedded
/// unchanged. A project's CLI depends on `sc-transport` and uses that type
/// directly. [`endpoint_flags`](Self::endpoint_flags) are the repeated
/// `--endpoint` values the application's `main` already parsed.
///
/// The endpoint environment variable is not a field. `run` passes it to
/// [`sc_transport::resolve_endpoints`] as the environment source.
///
/// Construct it with [`Default`] or deserialize it. The type is non-exhaustive.
///
/// # Examples
///
/// ```
/// use sc_runtime::DaemonConfig;
///
/// fn assert_de<T: serde::de::DeserializeOwned>() {}
/// assert_de::<DaemonConfig>();
/// let mut config = DaemonConfig::default();
/// config.transport.tcp_port = Some(9);
/// # let _ = config;
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct DaemonConfig {
    /// Endpoint, instance root, and Windows TCP port from `sc-transport`.
    #[serde(flatten)]
    pub transport: TransportConfig,
    /// Repeated `--endpoint` text, if supplied by the application.
    #[serde(default)]
    pub endpoint_flags: Vec<String>,
    /// Request and shutdown limits.
    #[serde(default)]
    pub limits: ServeLimits,
}

impl DaemonConfig {
    pub(crate) fn flag_os(&self) -> Vec<OsString> {
        self.endpoint_flags.iter().map(OsString::from).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_limits_accept_duration_units_and_defaults() {
        let limits: ServeLimits = serde_json::from_str(
            r#"{"request_timeout":"250ms","drain_timeout":"2m","body_limit_bytes":17}"#,
        )
        .expect("limits");
        assert_eq!(limits.request_timeout, Duration::from_millis(250));
        assert_eq!(limits.drain_timeout, Duration::from_secs(120));
        assert_eq!(limits.body_limit_bytes, 17);
        assert_eq!(
            ServeLimits::default(),
            ServeLimits {
                request_timeout: Duration::from_secs(30),
                drain_timeout: Duration::from_secs(30),
                body_limit_bytes: 2 * 1024 * 1024,
            }
        );
    }

    #[test]
    fn durations_outside_the_runtime_clock_range_are_config_errors() {
        for field in ["request_timeout", "drain_timeout"] {
            let json = format!(r#"{{"{field}":"18446744073709551615s"}}"#);
            let error = serde_json::from_str::<ServeLimits>(&json)
                .expect_err("unrepresentable deadline must be refused before serving");
            let message = error.to_string();
            assert!(message.contains(field), "{message}");
            assert!(message.contains("18446744073709551615s"), "{message}");
        }
    }

    #[test]
    fn malformed_duration_uses_config_error_with_field_and_value() {
        let error = serde_json::from_str::<ServeLimits>(r#"{"request_timeout":"soon"}"#)
            .expect_err("invalid duration");
        let message = error.to_string();
        assert!(message.contains("request_timeout"), "{message}");
        assert!(message.contains("soon"), "{message}");
    }
}
