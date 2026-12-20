//! Runtime constants.

use std::time::Duration;

pub(crate) const LOCK_FILE: &str = "daemon.lock";

pub(crate) const HEALTH: &str = "/health";

pub(crate) const OPENAPI: &str = "/openapi.json";

pub(crate) const METRICS: &str = "/metrics";

pub(crate) const MCP: &str = "/mcp";

pub(crate) const REQUEST_ID: &str = "x-request-id";

/// Maximum time one accepted request may spend in a handler.
pub(crate) const HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(test)]
#[test]
fn handler_timeout_matches_desktop_contract() {
    assert_eq!(HANDLER_TIMEOUT, Duration::from_secs(30));
}

pub(crate) const REQUEST_TIMEOUT_BODY: &str = "the handler exceeded its time limit";

pub(crate) const DRAIN_TIMEOUT_BODY: &str = "shutdown finished waiting for this request";

/// Stable code when a handler exceeds [`HANDLER_TIMEOUT`].
pub(crate) const CODE_REQUEST_TIMEOUT: &str = "RUNTIME.REQUEST_TIMEOUT";

/// Stable code when shutdown stops waiting for an in-flight handler.
pub(crate) const CODE_DRAIN_TIMEOUT: &str = "RUNTIME.DRAIN_TIMEOUT";

/// Wire `suggested_action` for [`CODE_REQUEST_TIMEOUT`].
pub(crate) const REQUEST_TIMEOUT_RECOVERY: &str =
    "completion may be unknown; reconcile the operation outcome before considering a replay";

/// Wire `suggested_action` for [`CODE_DRAIN_TIMEOUT`].
pub(crate) const DRAIN_TIMEOUT_RECOVERY: &str = "completion may be unknown; after serving resumes, reconcile the operation outcome before considering a replay";

/// Stable code when another daemon holds `<instance-root>/daemon.lock`.
pub(crate) const CODE_LOCK_HELD: &str = "RUNTIME.LOCK_HELD";

/// Stable code when the instance root cannot be prepared or the lock file cannot be opened.
pub(crate) const CODE_INSTANCE_FAILED: &str = "RUNTIME.INSTANCE_FAILED";

/// Stable code when endpoint resolution fails.
pub(crate) const CODE_ENDPOINT_FAILED: &str = "RUNTIME.ENDPOINT_FAILED";

/// Stable code when the listener cannot be bound.
pub(crate) const CODE_BIND_FAILED: &str = "RUNTIME.BIND_FAILED";

/// Stable code when serving the router fails.
pub(crate) const CODE_SERVE_FAILED: &str = "RUNTIME.SERVE_FAILED";

/// Stable code when the project router already defines a reserved runtime path.
pub(crate) const CODE_ROUTE_CONFLICT: &str = "RUNTIME.ROUTE_CONFLICT";

/// How long in-flight requests may finish after shutdown starts.
pub(crate) const DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

/// Extra time after [`DRAIN_TIMEOUT`] for connections to close once handlers return.
pub(crate) const DRAIN_BACKSTOP: Duration = Duration::from_secs(1);

#[cfg(feature = "test-util")]
/// Failure-only hang guard. Published test-util cannot depend on unpublished hexide-testing.
pub(crate) const STARTUP_BUDGET: Duration = Duration::from_secs(1800);
#[cfg(test)]
pub(crate) use hexide_testing::HANG_GUARD;

/// Invalid relative UI directory.
pub(crate) const CODE_UI_DIR_RELATIVE: &str = "RUNTIME.UI_DIR_RELATIVE";
/// Invalid configured Host authority.
pub(crate) const CODE_HOST_ENTRY_INVALID: &str = "RUNTIME.HOST_ENTRY_INVALID";
/// Rejected request Host.
pub(crate) const CODE_HOST_REJECTED: &str = "RUNTIME.HOST_REJECTED";

/// Maximum plain-text input rejection buffered for envelope conversion.
pub(crate) const INVALID_INPUT_BODY_LIMIT: usize = 64 * 1024;
