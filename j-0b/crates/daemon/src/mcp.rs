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
    pub fn new(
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
    #[tool(name = "widget_create", description = "Create one widget.", meta = ui_tool_meta())]
    async fn widget_create(
        &self,
        Parameters(body): Parameters<api_types::CreateWidget>,
    ) -> Result<rmcp::model::CallToolResult, sc_command::McpError> {
        service::create_widget(&self.stores, body).await.into_mcp()
    }

    /// Gets one widget by id.
    #[tool(name = "widget_get", description = "Get one widget by id.", meta = ui_tool_meta())]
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
impl ServerHandler for WidgetServer {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        let mut capabilities = rmcp::model::ServerCapabilities::builder()
            .enable_tools()
            .enable_resources()
            .build();
        if std::env::var("J0B_OMIT_CAPABILITY").as_deref() == Ok("1") {
            capabilities.resources = None;
        }
        capabilities.extensions = Some(std::collections::BTreeMap::from([(
            "io.modelcontextprotocol/ui".to_owned(),
            serde_json::Map::from_iter([("mimeTypes".to_owned(), serde_json::json!([VIEW_MIME]))]),
        )]));
        rmcp::model::ServerConfig::new(capabilities)
            .with_protocol_version(rmcp::model::ProtocolVersion::V_2025_11_25)
            .with_server_info(rmcp::model::Implementation::new("j-0b-widget", "0.1.0"))
    }

    async fn list_resources(
        &self,
        _: Option<rmcp::model::PaginatedRequestParams>,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListResourcesResult, rmcp::ErrorData> {
        let resources = if std::env::var("J0B_OMIT_LISTING").as_deref() == Ok("1") {
            vec![]
        } else {
            vec![
                rmcp::model::Resource::new(VIEW_URI, "Widget View")
                    .with_mime_type(VIEW_MIME)
                    .with_meta(ui_resource_meta()),
            ]
        };
        let mut result = rmcp::model::ListResourcesResult::default();
        result.resources = resources;
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: rmcp::model::ReadResourceRequestParams,
        _: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ReadResourceResponse, rmcp::ErrorData> {
        if request.uri != VIEW_URI {
            return Err(rmcp::ErrorData::resource_not_found("Unknown View", None));
        }
        let contents = rmcp::model::ResourceContents::text(
            include_str!("../../../view-dist/index.html"),
            VIEW_URI,
        )
        .with_mime_type(VIEW_MIME)
        .with_meta(ui_resource_meta());
        Ok(rmcp::model::ReadResourceResult::new(vec![contents]).into())
    }
}

const VIEW_URI: &str = "ui://widget/view.html";
const VIEW_MIME: &str = "text/html;profile=mcp-app";

fn ui_tool_meta() -> rmcp::model::MetaObject {
    serde_json::Map::from_iter([(
        "ui".to_owned(),
        serde_json::json!({
            "resourceUri": VIEW_URI, "visibility": ["model", "app"]
        }),
    )])
    .into()
}

fn ui_resource_meta() -> rmcp::model::MetaObject {
    serde_json::Map::from_iter([(
        "ui".to_owned(),
        serde_json::json!({
            "csp": { "connectDomains": [], "resourceDomains": [] }, "prefersBorder": true
        }),
    )])
    .into()
}

#[cfg(test)]
mod tests {
    use super::{Stores, service};

    fn accepts_service<F: Fn(Stores) -> R, R>(_: F) {}

    #[test]
    fn mcp_service_has_a_feature_stable_stores_constructor() {
        accepts_service(service);
    }
}
