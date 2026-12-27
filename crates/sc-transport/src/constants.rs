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

pub(crate) const BODY_PREVIEW_LIMIT: usize = 512;

pub(crate) const MISSING_TCP_PORT_DETAIL: &str = "set TransportConfig::tcp_port or pass a tcp: endpoint override; this crate has no default port";

#[cfg(unix)]
pub(crate) const DAEMON_SOCKET_FILE: &str = "daemon.sock";
