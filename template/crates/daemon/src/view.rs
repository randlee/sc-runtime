//! Embedded MCP App View, present only when the presentation is enabled.

use sc_command::mcp_app::{self, ViewUri};

const VIEW: ViewUri = match ViewUri::new("ui://widget/view.html") {
    Some(uri) => uri,
    None => panic!("invalid view uri"),
};
const VIEW_HTML: &str = include_str!("../../../ui/dist/view.html");

/// Returns the validated URI shared by the resource and tool metadata.
pub fn view_uri() -> ViewUri {
    VIEW
}

/// Returns the built, self-contained View with the MCP App MIME type.
pub fn read_view() -> rmcp::model::ReadResourceResult {
    mcp_app::contents(&view_uri(), VIEW_HTML)
}
