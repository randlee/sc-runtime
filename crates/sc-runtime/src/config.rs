//! Daemon settings the application loads before [`crate::Daemon::builder`].

use axum::http::uri::Authority;
use sc_transport::TransportConfig;
use serde::Deserialize;

use crate::error::RuntimeError;

/// Settings `run` reads. The application loads this value. This crate does not.
///
/// [`transport`](Self::transport) is the `sc-transport` configuration, embedded
/// unchanged. A project's CLI depends on `sc-transport` and uses that type
/// directly. [`endpoint_flag`](Self::endpoint_flag) is the `--endpoint` value
/// the application's `main` already parsed. Absent means the flag was not
/// passed.
///
/// The endpoint environment variable is not a field. `run` passes this value to
/// [`sc_transport::resolve_endpoint_from_env`], which reads that variable.
///
/// Construct it with [`Default`] or deserialize it. The type is
/// non-exhaustive. v0.1 binds the one endpoint inside `transport`.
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
    /// `--endpoint` text. `None` means the flag was absent.
    ///
    /// A present value that does not parse fails endpoint resolution. It does
    /// not fall through to the environment or the platform default.
    #[serde(default)]
    pub endpoint_flag: Option<String>,
    /// TCP Host allow-list: `host` accepts any port; `host:port` accepts that port.
    /// Empty disables the router check and keeps rmcp's configured defaults.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// Absolute built UI directory, served below routes with an `index.html` fallback.
    #[serde(default)]
    pub ui_dir: Option<std::path::PathBuf>,
}

impl DaemonConfig {
    pub(crate) fn validate(&self) -> Result<Vec<Authority>, sc_error::Error> {
        if let Some(dir) = self.ui_dir.as_ref().filter(|dir| dir.is_relative()) {
            return Err(RuntimeError::ui_dir_relative(dir));
        }
        self.allowed_hosts
            .iter()
            .map(|host| host_authority(host).ok_or_else(|| RuntimeError::host_entry_invalid(host)))
            .collect()
    }
}

pub(crate) fn host_authority(value: &str) -> Option<Authority> {
    let authority = value.parse::<Authority>().ok()?;
    let suffix = value.strip_prefix(authority.host())?;
    (suffix.is_empty() || (suffix.starts_with(':') && authority.port_u16().is_some()))
        .then_some(authority)
}
