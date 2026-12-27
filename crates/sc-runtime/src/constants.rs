//! Runtime constants.

use std::time::Duration;

pub(crate) const LOCK_FILE: &str = "daemon.lock";

pub(crate) const HEALTH: &str = "/health";

pub(crate) const OPENAPI: &str = "/openapi.json";

pub(crate) const METRICS: &str = "/metrics";

pub(crate) const MCP: &str = "/mcp";

pub(crate) const REQUEST_ID: &str = "x-request-id";

pub(crate) const REQUEST_TIMEOUT_BODY: &str = crate::codes::REQUEST_TIMEOUT.message();

pub(crate) const DRAIN_TIMEOUT_BODY: &str = crate::codes::DRAIN_TIMEOUT.message();

/// Wire hint for [`crate::codes::REQUEST_TIMEOUT`].
pub(crate) const REQUEST_TIMEOUT_RECOVERY: &str = crate::codes::REQUEST_TIMEOUT.hint();

/// Wire hint for [`crate::codes::DRAIN_TIMEOUT`].
pub(crate) const DRAIN_TIMEOUT_RECOVERY: &str = crate::codes::DRAIN_TIMEOUT.hint();

/// How long in-flight requests may finish after shutdown starts.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

/// Extra time after [`DRAIN_TIMEOUT`] for connections to close once handlers return.
pub(crate) const DRAIN_BACKSTOP: Duration = Duration::from_secs(1);

#[cfg(feature = "test-util")]
pub(crate) const EXITED_BEFORE_READY: &str = "daemon exited before it was ready";
#[cfg(feature = "test-util")]
pub(crate) const JOIN_PANIC: &str = "daemon task panicked";
#[cfg(any(test, feature = "test-util"))]
pub(crate) use hexide_testing::HANG_GUARD;

/// Maximum plain-text input rejection buffered for envelope conversion.
pub(crate) const INVALID_INPUT_BODY_LIMIT: usize = 64 * 1024;
