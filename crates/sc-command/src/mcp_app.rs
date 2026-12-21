//! MCP App resources and metadata using rmcp protocol values.

use rmcp::model::{MetaObject, ReadResourceResult, Resource, ResourceContents, ServerCapabilities};

/// MIME type for an MCP App HTML view.
pub const MIME: &str = crate::constants::MCP_APP_MIME;

/// A statically validated `ui://` view URI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewUri(&'static str);
impl ViewUri {
    /// Returns `None` unless the URI starts with `ui://` and has a remainder.
    pub const fn new(uri: &'static str) -> Option<Self> {
        match uri.as_bytes() {
            [b'u', b'i', b':', b'/', b'/', _, ..] => Some(Self(uri)),
            _ => None,
        }
    }
    /// Returns the original URI.
    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}
/// Declares the view as an MCP resource.
pub fn resource(uri: &ViewUri, name: &str) -> Resource {
    Resource::new(uri.as_str(), name).with_mime_type(MIME)
}
/// Returns the HTML view content in the 2026-01-26 response shape.
pub fn contents(uri: &ViewUri, html: &str) -> ReadResourceResult {
    let mut result = ReadResourceResult::new(vec![
        ResourceContents::text(html, uri.as_str()).with_mime_type(MIME),
    ]);
    result.result_type = None;
    result
}
/// Associates a tool with the view.
pub fn tool_meta(uri: &ViewUri) -> MetaObject {
    let mut meta = MetaObject::new();
    meta.0.insert(
        "ui".into(),
        serde_json::json!({"resourceUri": uri.as_str()}),
    );
    meta
}
/// Advertises tools, resources and the MCP Apps extension.
pub fn capabilities() -> ServerCapabilities {
    let mut capabilities = ServerCapabilities::default();
    capabilities.tools = Some(Default::default());
    capabilities.resources = Some(Default::default());
    capabilities.extensions = Some(
        [(
            crate::constants::MCP_APP_EXTENSION.into(),
            [("mimeTypes".into(), serde_json::json!([MIME]))]
                .into_iter()
                .collect(),
        )]
        .into(),
    );
    capabilities
}
