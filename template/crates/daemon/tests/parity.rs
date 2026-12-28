use std::path::PathBuf;

use hexide_testing::{HANG_GUARD, await_guarded, child, declared_env};
use std::process::Stdio;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

const NODE_MISSING: &str = "PARITY.NODE_MISSING SC_UI_NODE must name the node executable — install Node 22 and set SC_UI_NODE";

#[path = "support/project.rs"]
mod project;

fn node() -> PathBuf {
    node_path(std::env::var_os("SC_UI_NODE").map(PathBuf::from)).expect(NODE_MISSING)
}

fn node_path(candidate: Option<PathBuf>) -> Result<PathBuf, &'static str> {
    let path = candidate.ok_or(NODE_MISSING)?;
    let metadata = path.metadata().map_err(|_| NODE_MISSING)?;
    if !metadata.is_file() {
        return Err(NODE_MISSING);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(NODE_MISSING);
        }
    }
    Ok(path)
}

#[cfg(unix)]
#[test]
fn node_rejects_a_file_without_execute_permission() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp directory");
    let path = dir.path().join("node");
    std::fs::write(&path, b"node placeholder").expect("write node file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .expect("set non-executable mode");

    assert_eq!(node_path(Some(path)), Err(NODE_MISSING));
}

#[tokio::test]
async fn http_and_mcp_operation_envelopes_match() {
    let node = node();
    let ui = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    if !ui.join("node_modules/@synaptic-canvas/runtime-ui").exists() {
        panic!(
            "PARITY.UI_NOT_INSTALLED ui/node_modules/@synaptic-canvas/runtime-ui is missing — run just ui-install"
        );
    }
    let project = project::Project::open()
        .await
        .expect("open configured stores")
        .expect("parity requires configured databases");
    let daemon = project.serve().await.expect("start fixture daemon");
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
    let mut environment = declared_env(&["SYSTEMROOT"]);
    environment.insert(
        "PATH".to_owned(),
        node.parent()
            .expect("node directory")
            .to_string_lossy()
            .into_owned(),
    );
    environment.insert(
        "SC_PARITY_MCP".to_owned(),
        if {{project-name | replace: "-", "_"}}_daemon::MCP_ENABLED { "1" } else { "0" }.to_owned(),
    );
    environment.insert(
        "SC_PARITY_HANG_GUARD_MS".to_owned(),
        HANG_GUARD.as_millis().to_string(),
    );
    let mut command = Command::from(child(node.to_str().expect("UTF-8 node path"), &environment));
    command
        .current_dir(&ui)
        .arg("test/parity.mjs")
        .arg(format!("http://{address}"))
        .arg(created_id)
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
    let status = await_guarded(child.wait(), &"parity client")
        .await
        .expect("wait for UI parity client");
    let stdout = await_guarded(stdout, &"parity stdout")
        .await
        .expect("stdout task");
    let stderr = await_guarded(stderr, &"parity stderr")
        .await
        .expect("stderr task");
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
    if {{project-name | replace: "-", "_"}}_daemon::MCP_ENABLED {
        let mcp = result["mcp"].as_array().expect("MCP results");
        assert_eq!(http.len(), mcp.len());
        for (http, mcp) in http.iter().zip(mcp) {
            assert_eq!(http["ok"], mcp["ok"], "http={http} mcp={mcp}");
            assert_eq!(
                http["error"]["class"], mcp["error"]["class"],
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
