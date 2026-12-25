//! Generated web defaults admit the IPv6 loopback Host.

use sc_runtime::{Daemon, testing::DaemonFixture};
use sc_transport::{AppName, Client};
use utoipa_axum::router::OpenApiRouter;

#[tokio::test]
async fn generated_config_serves_ui_for_ipv6_loopback_host() {
    let mut config: {{project-name | replace: "-", "_"}}_daemon::AppConfig =
        serde_json::from_str(include_str!("../../../config/default.json")).expect("default config");
    assert_eq!(
        config.daemon.allowed_hosts,
        ["localhost", "127.0.0.1", "[::1]"]
    );
    let endpoint = config
        .daemon
        .transport
        .endpoint
        .as_deref()
        .expect("endpoint");
    let address: std::net::SocketAddr = endpoint
        .strip_prefix("tcp:")
        .expect("TCP endpoint")
        .parse()
        .expect("endpoint address");
    assert_eq!(address.ip(), std::net::Ipv4Addr::LOCALHOST);
    assert_ne!(address.port(), 0);

    let root = tempfile::tempdir().expect("instance directory");
    let ui = root.path().join("ui");
    std::fs::create_dir(&ui).expect("UI directory");
    std::fs::write(ui.join("index.html"), "\"ui-ready\"").expect("index");
    config.daemon.ui_dir = Some(ui);
    config.daemon.transport.instance_root = Some(root.path().to_path_buf());
    config.daemon.endpoint_flag = Some("tcp:127.0.0.1:0".into());
    let name = AppName::new({{project-name | replace: "-", "_"}}_daemon::APP_NAME).expect("app name");
    let server = DaemonFixture::start_with(
        Daemon::builder(&name, &config.daemon)
            .stores(|| async { Ok(()) })
            .routes(|()| OpenApiRouter::new()),
        || async {},
    )
    .await
    .expect("start daemon");
    let client = Client::new(server.endpoint().clone())
        .expect("client")
        .with_header("host", "[::1]")
        .expect("Host header");
    let body: String = client.get("/").await.expect("GET /");
    assert_eq!(body, "ui-ready");
    server.shutdown().await.expect("shutdown");
}
