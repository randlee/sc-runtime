//! REST and CLI proof. MCP coverage lives in `widget_mcp.rs` when that option is on.

use std::ffi::OsStr;
use std::future::Future;

use cli::{APP_NAME, CliArgs, CliCommand, DaemonAction};
use sc_runtime::DaemonConfig;
use sc_runtime::testing::DaemonFixture;
use sc_transport::{AppName, TransportConfig, resolve_endpoint};
use serde_json::{Value, json};

#[tokio::test(start_paused = true)]
async fn create_and_get_match_across_rest_and_cli() {
    with_clock_held(create_and_get_match_across_rest_and_cli_inner()).await;
}

async fn create_and_get_match_across_rest_and_cli_inner() {
    let fixture = start().await;
    let endpoint = fixture.endpoint_str();
    let app = AppName::new(APP_NAME).expect("app");
    let mut transport = TransportConfig::default();
    transport.instance_root = Some(fixture.instance_root().to_path_buf());
    let resolved =
        resolve_endpoint(&app, Some(OsStr::new(&endpoint)), None, &transport).expect("resolve");
    assert_eq!(resolved.to_string(), endpoint);

    let created = rest(&fixture, "/ops/widget.create", json!({ "name": "demo" })).await;
    assert_eq!(created["ok"], true);
    let id = created["data"]["id"].as_str().expect("id").to_owned();

    let rest_get = rest(&fixture, "/ops/widget.get", json!({ "id": id })).await;
    let cli_get = cli_json(
        &endpoint,
        &["widget".into(), "get".into(), "--id".into(), id],
    )
    .await;
    assert_eq!(rest_get, cli_get);
    assert_eq!(cli_get["data"]["name"], "demo");

    let missing = "missing-widget-id";
    let rest_missing = rest(&fixture, "/ops/widget.get", json!({ "id": missing })).await;
    let cli_missing = cli_json(
        &endpoint,
        &["widget".into(), "get".into(), "--id".into(), missing.into()],
    )
    .await;
    assert_eq!(rest_missing, cli_missing);
    assert_widget_error(&rest_missing, "WIDGET.NOT_FOUND", "not_found");

    let rest_blank = rest(&fixture, "/ops/widget.create", json!({ "name": "  " })).await;
    let cli_blank = cli_json(
        &endpoint,
        &[
            "widget".into(),
            "create".into(),
            "--name".into(),
            "  ".into(),
        ],
    )
    .await;
    assert_eq!(rest_blank, cli_blank);
    assert_widget_error(&rest_blank, "WIDGET.NAME_BLANK", "invalid_input");

    fixture.shutdown().await.expect("shutdown");
}

#[cfg(unix)]
#[tokio::test]
async fn report_only_does_not_create_daemon_artifacts() {
    let dir = tempfile::tempdir().expect("temp");
    let socket = dir.path().join("missing.sock");
    let endpoint = format!("uds:{}", socket.display());
    assert_report_only(&endpoint).await;
    assert!(!socket.exists());
    assert!(!dir.path().join("daemon.lock").exists());
    assert!(!dir.path().join("daemon.sock").exists());
}

#[cfg(unix)]
async fn assert_report_only(endpoint: &str) {
    let args = [
        "--json".into(),
        "--endpoint".into(),
        endpoint.to_owned(),
        "widget".into(),
        "get".into(),
        "--id".into(),
        "absent".into(),
    ];
    let command = cli::parse(&args).expect("parse");
    assert!(!matches!(
        command.command,
        CliCommand::Daemon {
            action: DaemonAction::Start
        }
    ));
    let (code, text) = cli::execute(command).await;
    assert_eq!(code, std::process::ExitCode::from(1));
    let body: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(body["ok"], false);
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["code"], "DAEMON.NOT_RUNNING");
    assert_eq!(
        body["error"]["suggested_action"],
        format!("run {APP_NAME} daemon start")
    );
    assert!(matches!(
        cli::parse(&["daemon".into(), "start".into()]).expect("start"),
        CliArgs {
            json: false,
            command: CliCommand::Daemon {
                action: DaemonAction::Start
            },
            ..
        }
    ));
    let binary = cli::daemon_binary().expect("binary");
    assert!(
        binary
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == format!("{APP_NAME}-daemon"))
    );
}

#[tokio::test(start_paused = true)]
async fn cli_keeps_unknown_envelope_content() {
    with_clock_held(cli_keeps_unknown_envelope_content_inner()).await;
}

async fn cli_keeps_unknown_envelope_content_inner() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind");
    let address = listener.local_addr().expect("addr");
    let body = json!({
        "version": "9",
        "ok": true,
        "data": {"id": "kept", "name": "demo", "extra": {"kept": true}},
        "error": null
    });
    let encoded = serde_json::to_vec(&body).expect("encode");
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        read_http_request(&mut stream).await;
        let header = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            encoded.len()
        );
        tokio::io::AsyncWriteExt::write_all(&mut stream, header.as_bytes())
            .await
            .expect("head");
        tokio::io::AsyncWriteExt::write_all(&mut stream, &encoded)
            .await
            .expect("body");
        let _ = tokio::io::AsyncWriteExt::shutdown(&mut stream).await;
    });
    let endpoint = format!("tcp:{address}");
    let printed = cli_json(
        &endpoint,
        &[
            "widget".into(),
            "create".into(),
            "--name".into(),
            "demo".into(),
        ],
    )
    .await;
    assert_eq!(printed, body);
    server.abort();
}

async fn with_clock_held<T>(work: impl Future<Output = T>) -> T {
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let (expired_tx, mut expired_rx) = tokio::sync::oneshot::channel();
    let guard = tokio::task::spawn_blocking(move || {
        let _ = started_tx.send(());
        if matches!(
            release_rx.recv_timeout(sc_cron::ManualClock::HANG_GUARD),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ) {
            let _ = expired_tx.send(());
        }
    });
    started_rx.await.expect("clock guard started");

    let result = tokio::select! {
        value = work => Ok(value),
        _ = &mut expired_rx => Err(()),
    };
    let _ = release_tx.send(());
    guard.await.expect("clock guard completed");
    result.expect("widget CLI test exceeded HANG_GUARD")
}

async fn start() -> DaemonFixture {
    let app = AppName::new(APP_NAME).expect("app");
    DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&app, &fixture_config())
            .stores(open_temp)
            .routes(daemon::routes::router),
        || async {},
    )
    .await
    .expect("start")
}

fn fixture_config() -> DaemonConfig {
    #[cfg(unix)]
    {
        DaemonConfig::default()
    }
    #[cfg(not(unix))]
    {
        let mut config = DaemonConfig::default();
        // Port 0 binds an ephemeral port. The fixture reads the bound address
        // from the listener after `sc-transport` accepts the socket.
        config.endpoint_flag = Some("tcp:127.0.0.1:0".to_owned());
        config
    }
}

include!("open/{{db}}.rs");

async fn rest(fixture: &DaemonFixture, path: &str, body: Value) -> Value {
    fixture.client().post(path, &body).await.expect("rest")
}

async fn cli_json(endpoint: &str, tail: &[String]) -> Value {
    let mut args = vec!["--json".into(), "--endpoint".into(), endpoint.to_owned()];
    args.extend(tail.iter().cloned());
    let command = cli::parse(&args).expect("parse");
    let (_code, text) = cli::execute(command).await;
    serde_json::from_str(&text).expect("cli json")
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    let mut tmp = [0_u8; 1024];
    loop {
        let read = stream.read(&mut tmp).await.expect("read");
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..read]);
        let Some(split) = buf.windows(4).position(|window| window == b"\r\n\r\n") else {
            if buf.len() > 65_536 {
                break;
            }
            continue;
        };
        let headers = String::from_utf8_lossy(&buf[..split]);
        let length = headers.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        });
        let Some(length) = length else {
            break;
        };
        if buf.len() >= split + 4 + length {
            break;
        }
    }
}

fn assert_widget_error(body: &Value, code: &str, kind: &str) {
    assert_eq!(body["ok"], false);
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["code"], code);
    assert_eq!(body["error"]["kind"], kind);
    assert!(body["error"]["details"]["cause"].is_string());
    assert!(body["error"]["suggested_action"].is_string());
}
