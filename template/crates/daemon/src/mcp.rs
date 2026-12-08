//! MCP adapters. Present only when the mcp option is on.
//!
//! `LocalSessionManager` is the manager type rmcp's stateless HTTP service
//! requires. It is not an application session store. Session mode is off and
//! responses are JSON, so a client can call a tool without initializing a
//! session.

use std::sync::Arc;

use rmcp::ServerHandler;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{tool, tool_handler, tool_router};
use sc_command::IntoMcp;
use service::Stores;

/// Binds the existing MCP service to the application-owned composition root.
pub(crate) fn runtime_service(
    state: crate::composition::RuntimeStores,
) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    build(move || {
        WidgetServer::new(
            state.stores.clone(),
            #[cfg(feature = "cron")]
            Some(state.cron.clone()),
        )
    })
}

fn build(
    factory: impl Fn() -> WidgetServer + Send + Sync + 'static,
) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    StreamableHttpService::new(
        move || Ok(factory()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    )
}

/// Builds the stateless MCP service mounted at `/mcp`.
pub fn service(stores: Stores) -> StreamableHttpService<WidgetServer, LocalSessionManager> {
    build(move || {
        WidgetServer::new(
            stores.clone(),
            #[cfg(feature = "cron")]
            None,
        )
    })
}

/// Tool host holding the shared stores value.
#[derive(Clone)]
pub struct WidgetServer {
    stores: Stores,
    #[cfg(feature = "cron")]
    cron: Option<sc_cron::Cron<sc_runtime_db_sqlite::SharedDb>>,
    tool_router: ToolRouter<Self>,
}

impl WidgetServer {
    fn new(
        stores: Stores,
        #[cfg(feature = "cron")] cron: Option<sc_cron::Cron<sc_runtime_db_sqlite::SharedDb>>,
    ) -> Self {
        // `#[tool_router]` records every `#[tool]` fn in that impl. It does not
        // honor `#[cfg]` on one fn, so delete tools are a second router. Create
        // and get are written once.
        let tool_router = Self::tool_router();
        #[cfg(any(feature = "general-db", feature = "cron"))]
        let mut tool_router = tool_router;
        #[cfg(feature = "general-db")]
        tool_router.merge(Self::delete_tools());
        #[cfg(feature = "cron")]
        if cron.is_some() {
            tool_router.merge(Self::cron_tools());
        }
        Self {
            stores,
            #[cfg(feature = "cron")]
            cron,
            tool_router,
        }
    }

    #[cfg(feature = "cron")]
    async fn invoke_cron(
        &self,
        verb: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, sc_command::OpError> {
        match &self.cron {
            Some(cron) => crate::cron::invoke(cron, verb, body).await,
            None => Err(sc_command::OpError::from_code(
                sc_command::ErrorKind::Unavailable,
                "CRON.DISABLED",
                "cron is not enabled",
            )),
        }
    }
}

#[tool_router(router = tool_router)]
impl WidgetServer {
    /// Creates one widget.
    #[tool(name = "widget_create", description = "Create one widget.")]
    async fn widget_create(
        &self,
        Parameters(body): Parameters<api_types::CreateWidget>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        service::create_widget(&self.stores, body).await.into_mcp()
    }

    /// Gets one widget by id.
    #[tool(name = "widget_get", description = "Get one widget by id.")]
    async fn widget_get(
        &self,
        Parameters(body): Parameters<api_types::GetWidget>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        service::get_widget(&self.stores, body).await.into_mcp()
    }
}

#[cfg(feature = "cron")]
#[tool_router(router = cron_tools)]
impl WidgetServer {
    /// Adds one application schedule.
    #[tool(name = "cron_add", description = "Add one cron schedule.")]
    async fn cron_add(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("add", body).await.into_mcp()
    }

    /// Lists all application schedules.
    #[tool(name = "cron_list", description = "List cron schedules.")]
    async fn cron_list(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("list", body).await.into_mcp()
    }

    /// Removes one application schedule.
    #[tool(name = "cron_remove", description = "Remove one cron schedule.")]
    async fn cron_remove(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("remove", body).await.into_mcp()
    }

    /// Enables one application schedule.
    #[tool(name = "cron_enable", description = "Enable one cron schedule.")]
    async fn cron_enable(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("enable", body).await.into_mcp()
    }

    /// Disables one application schedule.
    #[tool(name = "cron_disable", description = "Disable one cron schedule.")]
    async fn cron_disable(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("disable", body).await.into_mcp()
    }

    /// Triggers one application schedule now.
    #[tool(name = "cron_trigger", description = "Trigger one cron schedule now.")]
    async fn cron_trigger(
        &self,
        Parameters(body): Parameters<serde_json::Value>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        self.invoke_cron("trigger", body).await.into_mcp()
    }
}

/// Delete tools. Merged into the shared router only when `general-db` is on.
#[cfg(feature = "general-db")]
#[tool_router(router = delete_tools)]
impl WidgetServer {
    /// Deletes one widget. Same service call as `delete_row` on `widgets`.
    #[tool(name = "widget_delete", description = "Delete one widget.")]
    async fn widget_delete(
        &self,
        Parameters(body): Parameters<api_types::DeleteWidget>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        service::delete_widget(&self.stores, body).await.into_mcp()
    }

    /// Deletes one row.
    #[tool(name = "delete_row", description = "Delete one row.")]
    async fn delete_row(
        &self,
        Parameters(body): Parameters<api_types::DeleteRow>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        service::delete_row(&self.stores, &body.table, &body.id)
            .await
            .into_mcp()
    }
}

#[tool_handler(router = self.tool_router)]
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
