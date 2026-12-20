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
use service::Stores;

/// Binds MCP to the application-owned composition root.
pub(crate) fn runtime_service(
    state: crate::composition::RuntimeStores,
) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    build(move || {
        crate::ops::build(
            state.stores.clone(),
            #[cfg(feature = "cron")]
            Some(state.cron.clone()),
        )
        .map(|built| WidgetServer::new(built.tools))
        .map_err(|error| std::io::Error::other(error.to_string()))
    })
}

fn build(
    factory: impl Fn() -> Result<WidgetServer, std::io::Error> + Send + Sync + 'static,
) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    StreamableHttpService::new(
        factory,
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    )
}

/// Builds the stateless MCP service mounted at `/mcp`.
pub fn service(stores: Stores) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    build(move || {
        crate::ops::build(
            stores.clone(),
            #[cfg(feature = "cron")]
            None,
        )
        .map(|built| WidgetServer::new(built.tools))
        .map_err(|error| std::io::Error::other(error.to_string()))
    })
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
impl ServerHandler for WidgetServer {}

#[cfg(test)]
mod tests {
    use super::{Stores, service};

    fn accepts_service<F: Fn(Stores) -> R, R>(_: F) {}

    #[test]
    fn mcp_service_has_a_feature_stable_stores_constructor() {
        accepts_service(service);
    }
}
