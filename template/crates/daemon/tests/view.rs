#![cfg(feature = "mcp-app")]

use sc_runtime::{Daemon, DaemonConfig, testing::DaemonFixture};
use sc_transport::{AppName, Client};
use serde_json::{Value, json};

#[tokio::test]
async fn view_resource_and_tool_metadata_are_served_over_mcp() {
    let root = tempfile::tempdir().expect("private store root");
    let app = AppName::new(daemon::APP_NAME).expect("app name");
    let mut config: daemon::AppConfig =
        serde_json::from_str(include_str!("../../../config/default.json")).expect("config");
    config.daemon.transport.instance_root = Some(root.path().to_path_buf());
    let stores = daemon::open_stores(daemon::store_targets(&config, &app).expect("targets"))
        .await
        .expect("stores");
    let state = daemon::composition::RuntimeStores::new(
        stores,
        #[cfg(feature = "cron")]
        None,
    )
    .expect("registered operations");
    let mut transport = DaemonConfig::default();
    transport.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let fixture = DaemonFixture::start_with(
        daemon::composition::wire(
            Daemon::builder(&app, &transport).stores(move || async move { Ok(state) }),
        ),
        || async {},
    )
    .await
    .expect("serving daemon");
    let client = Client::new(fixture.endpoint().clone())
        .expect("client")
        .with_header("accept", "application/json, text/event-stream")
        .expect("MCP accept");

    let initialized = rpc(
        &client,
        "initialize",
        json!({
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name":"view-test", "version":"0.1.0"}
        }),
    )
    .await;
    let capabilities = &initialized["result"]["capabilities"];
    assert!(capabilities["tools"].is_object());
    assert!(capabilities["resources"].is_object());
    assert_eq!(
        capabilities["extensions"]["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!(["text/html;profile=mcp-app"])
    );
    assert_eq!(
        initialized["result"]["serverInfo"]["name"],
        daemon::APP_NAME
    );

    let tools = rpc(&client, "tools/list", json!({})).await;
    let get = tools["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == "widget_get")
        .expect("widget_get");
    assert_eq!(get["_meta"]["ui"]["resourceUri"], "ui://widget/view.html");
    let resources = rpc(&client, "resources/list", json!({})).await;
    let listed = resources["result"]["resources"]
        .as_array()
        .expect("resources");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["uri"], "ui://widget/view.html");
    assert_eq!(listed[0]["name"], "widget-view");
    assert_eq!(listed[0]["mimeType"], "text/html;profile=mcp-app");

    let read = rpc(
        &client,
        "resources/read",
        json!({"uri":"ui://widget/view.html"}),
    )
    .await;
    let contents = &read["result"]["contents"][0];
    assert_eq!(contents["mimeType"], "text/html;profile=mcp-app");
    assert_eq!(contents["uri"], "ui://widget/view.html");
    assert_eq!(contents["text"], include_str!("../../../ui/dist/view.html"));
    let unknown = rpc(
        &client,
        "resources/read",
        json!({"uri":"ui://widget/missing.html"}),
    )
    .await;
    assert_eq!(
        unknown["error"]["code"],
        rmcp::model::ErrorCode::RESOURCE_NOT_FOUND.0
    );
    assert_eq!(
        unknown["error"]["message"],
        "unknown resource: ui://widget/missing.html"
    );
    fixture.shutdown().await.expect("daemon shutdown");
}

async fn rpc(client: &Client, method: &str, params: Value) -> Value {
    client
        .post(
            "/mcp",
            &json!({
                "jsonrpc":"2.0", "id":1, "method":method, "params":params
            }),
        )
        .await
        .expect("MCP response")
}
