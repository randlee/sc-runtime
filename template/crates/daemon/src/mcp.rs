//! MCP adapters. Present only when the mcp option is on.
//!
//! `LocalSessionManager` is the manager type rmcp's stateless HTTP service
//! requires. It is not an application session store. Session mode is off and
//! responses are JSON, so a client can call a tool without initializing a
//! session.

use std::sync::Arc;

use rmcp::ServerHandler;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

/// Binds MCP to the application-owned composition root.
pub(crate) fn runtime_service(
    state: crate::composition::RuntimeStores,
    sessions: Arc<LocalSessionManager>,
) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    let tools = state.tools;
    StreamableHttpService::new(
        move || Ok(WidgetServer::new(tools.clone())),
        sessions,
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    )
}

/// Host for the native tool router.
#[derive(Clone)]
pub struct WidgetServer {
    tool_router: ToolRouter<Self>,
}

impl WidgetServer {
    /// Hosts a set of registered tools.
    pub fn new(tool_router: ToolRouter<Self>) -> Self {
        Self { tool_router }
    }
}

#[rmcp::tool_handler(router = self.tool_router)]
impl ServerHandler for WidgetServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        #[cfg(feature = "mcp-app")]
        let capabilities = sc_command::mcp_app::capabilities();
        #[cfg(not(feature = "mcp-app"))]
        let capabilities = rmcp::model::ServerCapabilities::builder()
            .enable_tools()
            .build();
        let implementation =
            rmcp::model::Implementation::new(crate::APP_NAME, env!("CARGO_PKG_VERSION"));
        rmcp::model::ServerConfig::new(capabilities).with_server_info(implementation)
    }

    #[cfg(feature = "mcp-app")]
    async fn list_resources(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListResourcesResult, rmcp::ErrorData> {
        Ok(rmcp::model::ListResourcesResult::with_all_items(vec![
            sc_command::mcp_app::resource(&crate::view::view_uri(), "widget-view"),
        ]))
    }

    #[cfg(feature = "mcp-app")]
    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, rmcp::ErrorData> {
        if request.uri != crate::view::view_uri().as_str() {
            return Err(rmcp::ErrorData::resource_not_found(
                format!("unknown resource: {}", request.uri),
                None,
            ));
        }
        Ok(crate::view::read_view().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_advertises_tools_and_only_the_selected_view() {
        let server = WidgetServer::new(ToolRouter::new());
        let info = server.get_info();
        assert_eq!(info.server_info.name, crate::APP_NAME);
        assert_eq!(info.server_info.version, env!("CARGO_PKG_VERSION"));
        let capabilities = info.capabilities;
        assert!(capabilities.tools.is_some());
        assert_eq!(capabilities.resources.is_some(), cfg!(feature = "mcp-app"));
        assert_eq!(capabilities.extensions.is_some(), cfg!(feature = "mcp-app"));
    }
}
