//! Runtime constants.

#[cfg(doc)]
use crate::router::with_body_limit;
use std::time::Duration;

pub(crate) const LOCK_FILE: &str = "daemon.lock";

pub(crate) const HEALTH: &str = "/health";

pub(crate) const OPENAPI: &str = "/openapi.json";

pub(crate) const METRICS: &str = "/metrics";

pub(crate) const MCP: &str = "/mcp";

pub(crate) const REQUEST_ID: &str = "x-request-id";

/// Maximum time one accepted request may spend in a handler.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Largest request body the daemon's extractors accept.
///
/// This is axum's extractor default of 2 MiB, stated on the runtime so the
/// limit is an application choice. [`with_body_limit`] applies it before the
/// server starts. A project route that streams a larger body layers
/// [`axum::extract::DefaultBodyLimit::disable`] or
/// [`axum::extract::DefaultBodyLimit::max`] on that route.
pub(crate) const DEFAULT_REQUEST_BODY_LIMIT: usize = 2_097_152;

pub(crate) const REQUEST_TIMEOUT_BODY: &str = "the handler exceeded its time limit";

pub(crate) const DRAIN_TIMEOUT_BODY: &str = "shutdown finished waiting for this request";

/// Stable code when a handler exceeds [`REQUEST_TIMEOUT`].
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
/// Upper bound for the caller's wait until the daemon thread reports serving.
pub(crate) const STARTUP_BUDGET: Duration = Duration::from_secs(30);

#[cfg(feature = "test-util")]
/// Upper bound for the in-thread `GET /health` probe. Shorter than
/// [`STARTUP_BUDGET`] so a probe that never succeeds is reported before the
/// caller gives up.
pub(crate) const SERVING_PROBE: Duration = Duration::from_secs(15);

#[cfg(feature = "test-util")]
/// Upper bound for joining the daemon thread after shutdown is signaled.
pub(crate) const SHUTDOWN_BUDGET: Duration = Duration::from_secs(10);

#[cfg(test)]
pub(crate) const HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(1800);
