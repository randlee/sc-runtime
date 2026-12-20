#[cfg(feature = "mcp")]
use mcp::WidgetServer as Server;
#[cfg(not(feature = "mcp"))]
type Server = ();

/// Whether this build registers MCP tools.
pub const MCP_ENABLED: bool = cfg!(feature = "mcp");
