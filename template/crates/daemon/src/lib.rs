//! HTTP adapters for the widget service.
//!
//! `/health` is mounted by sc-runtime and reports process liveness. It does
//! not check the widget database. `GET /ready` probes the configured stores.

{% if mcp %}#[cfg(feature = "mcp")] pub mod mcp;{% endif %}
#[cfg(feature = "mcp")]
use mcp::WidgetServer as Server;
#[cfg(not(feature = "mcp"))]
type Server = ();

/// Whether this build registers MCP tools.
pub const MCP_ENABLED: bool = cfg!(feature = "mcp");
pub mod composition;
pub mod codes;
#[cfg(feature = "scripts")]
pub mod scripts {
    include!("scripts.rs");
}
pub use composition::{endpoint, start};
#[cfg(feature = "cron")]
pub mod cron;
{% if ai %}#[cfg(any(feature = "cron", feature = "ai"))]{% else %}#[cfg(feature = "cron")]{% endif %}
mod env_sources;
pub mod observability;
pub mod ops;
pub mod routes;
{% if mcp_app %}#[cfg(feature = "mcp-app")] pub mod view;{% endif %}
{% if ai %}
{% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
pub mod ai;
#[cfg(feature = "ai")]
mod ai_origin;
{% endif %}

use std::path::PathBuf;

use sc_runtime::DaemonConfig;
use sc_transport::AppName;
use serde::Deserialize;

/// Generated application name. cargo-generate fills this from `--name`.
pub const APP_NAME: &str = "{{project-name}}";

/// Resolves the instance root from configuration or the transport default.
///
/// This does not invent an endpoint or a TCP port.
///
/// # Errors
///
/// Returns the transport error when the instance root cannot be resolved.
pub fn instance_root(config: &AppConfig, app: &AppName) -> Result<PathBuf, sc_error::Error> {
    if let Some(root) = &config.daemon.transport.instance_root {
        return Ok(root.clone());
    }
    sc_transport::instance_root(app)
}

include!("open/{{ db | replace: "postgres", "remote" | replace: "mysql", "remote" }}/{{db}}.rs");
