//! Fixed transport codes, messages and bounds.

#[cfg(doc)]
use crate::Client;
use std::time::Duration;

/// Default connect timeout applied by [`Client::new`].
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// Default whole-request timeout applied by [`Client::new`].
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

/// Maximum time the daemon allows an accepted request to spend in its handler.
pub const HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(test)]
#[test]
fn handler_timeout_is_thirty_seconds() {
    assert_eq!(HANDLER_TIMEOUT, Duration::from_secs(30));
}

pub(crate) const BODY_PREVIEW_LIMIT: usize = 512;

/// Stable code for an application name that fails [`crate::AppName`] construction.
pub const CODE_INVALID_NAME: &str = "APP.INVALID_NAME";

/// Stable code for an endpoint string that is not `uds:` or `tcp:`.
pub const CODE_INVALID_ENDPOINT: &str = "TRANSPORT.INVALID_ENDPOINT";

/// Stable code when the Windows platform default has no configured port.
pub const CODE_MISSING_TCP_PORT: &str = "TRANSPORT.MISSING_TCP_PORT";

/// Stable code when the per-user base directory cannot be determined.
pub const CODE_INSTANCE_ROOT: &str = "TRANSPORT.INSTANCE_ROOT_UNAVAILABLE";

/// Stable code when the daemon is not accepting connections.
pub const CODE_DAEMON_NOT_RUNNING: &str = "DAEMON.NOT_RUNNING";

/// Stable code when a response body is not the requested type.
pub const CODE_RESPONSE_DECODE: &str = "TRANSPORT.RESPONSE_DECODE";

/// Stable code when a connect or request timeout elapses.
pub const CODE_TIMED_OUT: &str = "TRANSPORT.TIMED_OUT";

/// Stable code for a client failure that is not a down daemon or a decode.
pub const CODE_REQUEST: &str = "TRANSPORT.REQUEST";

/// Stable code when binding a listener fails.
pub const CODE_BIND: &str = "TRANSPORT.BIND";

/// Stable code when another listener holds the endpoint lock.
pub const CODE_ENDPOINT_BUSY: &str = "TRANSPORT.ENDPOINT_BUSY";

/// Stable code when a UDS path exists and is not a socket.
pub const CODE_NOT_A_SOCKET: &str = "TRANSPORT.NOT_A_SOCKET";

/// Stable code when the platform cannot bind a UDS endpoint.
pub const CODE_UNSUPPORTED_ENDPOINT: &str = "TRANSPORT.UNSUPPORTED_ENDPOINT";

pub(crate) const MISSING_TCP_PORT_DETAIL: &str = "set TransportConfig::tcp_port or pass a tcp: endpoint override; this crate has no default port";

#[cfg(unix)]
pub(crate) const DAEMON_SOCKET_FILE: &str = "daemon.sock";
