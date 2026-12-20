use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

#[derive(Debug)]
enum ParityError {
    NodeMissing,
    UiNotInstalled,
}

impl std::fmt::Display for ParityError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NodeMissing => formatter.write_str("PARITY.NODE_MISSING SC_UI_NODE must name the node executable — install Node 22 and set SC_UI_NODE"),
            Self::UiNotInstalled => formatter.write_str("PARITY.UI_NOT_INSTALLED ui/node_modules/sc-runtime-ui is missing — run just ui-install"),
        }
    }
}

fn node() -> Result<PathBuf, ParityError> {
    let value = std::env::var_os("SC_UI_NODE").ok_or(ParityError::NodeMissing)?;
    let path = PathBuf::from(value);
    if !path.is_file() {
        return Err(ParityError::NodeMissing);
    }
    Ok(path)
}

#[tokio::test]
async fn http_and_mcp_operation_envelopes_match() {
    let node = node().unwrap_or_else(|error| panic!("{error}"));
    let ui = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    if !ui.join("node_modules/sc-runtime-ui").exists() {
        panic!("{}", ParityError::UiNotInstalled);
    }
    let root = tempfile::tempdir().expect("fixture stores root");
    let mut config: daemon::AppConfig =
        serde_json::from_str(include_str!("../../../config/default.json"))
            .expect("load generated default config");
    config.daemon.transport.instance_root = Some(root.path().to_path_buf());
    let transport_name = sc_transport::AppName::new(daemon::APP_NAME).expect("transport name");
    let stores = daemon::open_stores(
        daemon::store_targets(&config, &transport_name).expect("resolve fixture stores"),
    )
    .await
    .expect("open fixture stores");
    let runtime_stores = daemon::composition::RuntimeStores::new(
        stores,
        #[cfg(feature = "cron")]
        None,
    )
    .expect("register fixture operations");
    let mut config = sc_runtime::DaemonConfig::default();
    config.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
    let app = sc_transport::AppName::new(daemon::APP_NAME).expect("app name");
    let daemon = sc_runtime::testing::DaemonFixture::start_with(
        daemon::composition::wire(
            sc_runtime::Daemon::builder(&app, &config)
                .stores(move || async move { Ok(runtime_stores) }),
        ),
        || async {},
    )
    .await
    .expect("start fixture daemon");
    let created: serde_json::Value = daemon
        .client()
        .post("/ops/widget.create", &serde_json::json!({"name":"parity"}))
        .await
        .expect("create parity widget");
    let created_id = created["data"]["id"].as_str().expect("created id");
    let address = match daemon.endpoint() {
        sc_transport::Endpoint::Tcp(address) => address,
        _ => panic!("fixture endpoint must use TCP"),
    };
    let mut command = Command::new(&node);
    command
        .current_dir(&ui)
        .arg("test/parity.mjs")
        .arg(format!("http://{address}"))
        .arg(created_id)
        .env_clear()
        .env("PATH", node.parent().expect("node directory"))
        .env("SC_PARITY_MCP", if daemon::MCP_ENABLED { "1" } else { "0" })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().expect("run UI parity client");
    let mut stdout = child.stdout.take().expect("node stdout");
    let mut stderr = child.stderr.take().expect("node stderr");
    let stdout = tokio::spawn(async move {
        let mut bytes = Vec::new();
        stdout
            .read_to_end(&mut bytes)
            .await
            .expect("read node stdout");
        bytes
    });
    let stderr = tokio::spawn(async move {
        let mut bytes = Vec::new();
        stderr
            .read_to_end(&mut bytes)
            .await
            .expect("read node stderr");
        bytes
    });
    let status = tokio::time::timeout(Duration::from_secs(60), child.wait()).await;
    if status.is_err()
        && let Err(error) = child.kill().await
    {
        eprintln!("failed to stop timed-out parity client: {error}");
    }
    let stdout = stdout.await.expect("stdout task");
    let stderr = stderr.await.expect("stderr task");
    let status = status
        .unwrap_or_else(|_| {
            panic!(
                "PARITY.NODE_TIMEOUT stdout: {} stderr: {}",
                String::from_utf8_lossy(&stdout),
                String::from_utf8_lossy(&stderr)
            )
        })
        .expect("wait for UI parity client");
    assert!(
        status.success(),
        "node parity failed: stdout: {}; stderr: {}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&stdout).expect("parity JSON");
    let http = result["http"].as_array().expect("HTTP results");
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("../../../ui/parity.json")).expect("parity cases");
    assert_eq!(http.len(), cases.len());
    for (response, case) in http.iter().zip(&cases) {
        assert_eq!(
            response["ok"], case["expect_ok"],
            "case={case} response={response}"
        );
    }
    if daemon::MCP_ENABLED {
        let mcp = result["mcp"].as_array().expect("MCP results");
        assert_eq!(http.len(), mcp.len());
        for (http, mcp) in http.iter().zip(mcp) {
            assert_eq!(http["ok"], mcp["ok"], "http={http} mcp={mcp}");
            assert_eq!(
                http["error"]["kind"], mcp["error"]["kind"],
                "http={http} mcp={mcp}"
            );
            assert_eq!(
                http["error"]["code"], mcp["error"]["code"],
                "http={http} mcp={mcp}"
            );
        }
    }
    daemon.shutdown().await.expect("fixture shutdown");
}
