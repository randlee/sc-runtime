//! Endpoint and instance-root configuration shared by a CLI and a daemon.

use std::path::PathBuf;

use serde::Deserialize;

/// Endpoint and instance-root inputs the resolver reads from caller configuration.
///
/// A daemon can bind every endpoint in an ordered list. `endpoint` remains
/// available for one-endpoint configuration; use `endpoints` for a list.
/// Setting both fields is invalid. This type is `non_exhaustive` and has no
/// `additional_endpoints` field or reserved value.
///
/// Construct it with [`Default`], then set the fields you need. Other crates
/// cannot use a struct literal.
///
/// # Examples
///
/// ```
/// use sc_transport::TransportConfig;
///
/// fn assert_de<T: serde::de::DeserializeOwned>() {}
///
/// assert_de::<TransportConfig>();
/// let mut config = TransportConfig::default();
/// config.tcp_port = Some(9);
/// # let _ = config;
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct TransportConfig {
    /// Single endpoint text from configuration, in the same form as `--endpoint`.
    ///
    /// `None` means this source is absent. A present value that does not parse
    /// is an error and does not fall through to the platform default. This
    /// field cannot be set together with [`Self::endpoints`].
    #[serde(default)]
    pub endpoint: Option<String>,
    /// Ordered endpoint texts from configuration, each in the same form as `--endpoint`.
    ///
    /// An empty list means this source is absent. A nonempty list cannot be
    /// set together with [`Self::endpoint`].
    #[serde(default)]
    pub endpoints: Vec<String>,
    /// Instance root used unchanged in place of the per-user default.
    #[serde(default)]
    pub instance_root: Option<PathBuf>,
    /// TCP port for the Windows platform default (`127.0.0.1`).
    ///
    /// This crate has no hard-coded port. On Windows, an absent port with no
    /// endpoint override is [`crate::TransportError::MissingTcpPort`].
    #[serde(default)]
    pub tcp_port: Option<u16>,
}
