//! REST and CLI proof. MCP coverage lives in `widget_mcp.rs` when that option is on.

use std::ffi::OsStr;

use {{project-name | replace: "-", "_"}}_cli::{APP_NAME, Command};
use sc_runtime::DaemonConfig;
use sc_runtime::testing::DaemonFixture;
use sc_transport::{AppName, TransportConfig, resolve_endpoint};
use serde_json::{Value, json};

#[tokio::test]
async fn create_and_get_match_across_rest_and_cli() {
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
    assert_widget_error(&rest_missing, "WIDGET.NOT_FOUND", "NOT_FOUND");

    for name in ["", "  "] {
        let rest_blank = rest(&fixture, "/ops/widget.create", json!({ "name": name })).await;
        let cli_blank = cli_json(
            &endpoint,
            &[
                "widget".into(),
                "create".into(),
                "--name".into(),
                name.into(),
            ],
        )
        .await;
        assert_eq!(rest_blank, cli_blank);
        assert_widget_error(&rest_blank, "INPUT.INVALID", "INVALID_INPUT");
        assert!(rest_blank["error"]["details"].is_object());
        assert!(rest_blank["error"]["hints"].as_array().is_some_and(|hints| !hints.is_empty()));
    }

    fixture.shutdown().await.expect("shutdown");
}

#[tokio::test]
async fn cli_rejects_what_server_rejects() {
    let fixture = start().await;
    let path = sc_command::op_path(api_types::WIDGET_CREATE.as_str()).unwrap();
    let oversized = "x".repeat(api_types::MAX_WIDGET_NAME_LEN + 1);
    let name = oversized.as_str();
    let rest_error = rest(&fixture, &path, json!({"name": name})).await;
    let args = ["widget", "create", "--name", name].map(String::from);
    let parsed = {{project-name | replace: "-", "_"}}_cli::parse(&args).expect_err("CLI rejects the name before transport");
    assert_eq!(parsed.code().wire(), "INPUT.INVALID");
    assert_eq!(parsed.class().name(), "INVALID_INPUT");
    let cli_error: Value = serde_json::from_str(&parsed.to_json()).expect("sc-error document");
    assert_eq!(cli_error["code"], "INPUT.INVALID");
    assert_eq!(cli_error["class"], "INVALID_INPUT");
    let cause = cli_error["message"].as_str().expect("CLI cause");
    let message = rest_error["error"]["message"].as_str().expect("HTTP message");
    assert!(message.contains(cause), "{message:?} lacks {cause:?}");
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
    let command = {{project-name | replace: "-", "_"}}_cli::parse(&args).expect("parse");
    let Command::Op(command) = command else {
        panic!("expected a report-only operation");
    };
    let (code, text) = {{project-name | replace: "-", "_"}}_cli::execute(command).await;
    assert_eq!(code, std::process::ExitCode::from(1));
    let body: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(body["ok"], false);
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["code"], "DAEMON.NOT_RUNNING");
    assert_eq!(
        body["error"]["hints"][0],
        format!("run {APP_NAME} daemon start")
    );
    assert!(matches!(
        {{project-name | replace: "-", "_"}}_cli::parse(&["daemon".into(), "start".into()]).expect("start"),
        Command::DaemonStart { json: false }
    ));
    let binary = {{project-name | replace: "-", "_"}}_cli::daemon_binary().expect("binary");
    assert!(
        binary
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == format!("{APP_NAME}-daemon"))
    );
}

#[tokio::test]
async fn cli_keeps_unknown_envelope_content() {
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

async fn start() -> DaemonFixture {
    let app = AppName::new(APP_NAME).expect("app");
    DaemonFixture::start_with(
        daemon::composition::wire(sc_runtime::Daemon::builder(&app, &fixture_config()).stores(
            || async {
                let stores = open_temp().await?;
                {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                let (ai, doctors, ai_drain) = {
                    let config: Value =
                        serde_json::from_str(include_str!("../../../config/default.json"))
                            .map_err(|error| sc_error::standard::err_internal(error.to_string()))?;
                    let ai_config = config["ai"].clone();
                    let ai = daemon::ai::open(
                        &stores,
                        &ai_config,
                        daemon::ai::ProfileOverrides::default(),
                    )
                    .await?;
                    let profiles = daemon::ai::profiles(&ai_config)?;
                    let doctors = sc_command::Doctors::new(daemon::ai::doctor_skip(&ai_config)?)
                        .register(ai.clone())
                        .register(daemon::ai::ConfigDoctor::new("config"))
                        .register(daemon::ai::ProfileCheck::new(profiles.len()))
                        .clone();
                    (ai, doctors, tokio_util::sync::CancellationToken::new())
                };
                #[cfg(feature = "scripts")]
                let scripts = {
                    let config: Value =
                        serde_json::from_str(include_str!("../../../config/default.json"))
                            .map_err(|error| sc_error::standard::err_internal(error.to_string()))?;
                    let mut config = config["scripts"].clone();
                    config["directory"] = json!(
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts")
                    );
                    let logger = std::sync::Arc::new(
                        sc_command::observability::NoopCanonicalLog::named_or_default(APP_NAME),
                    );
                    let scripts = daemon::scripts::app(&stores, config, logger, None)
                        .and_then(daemon::scripts::build)?;
                    std::sync::Arc::new(scripts)
                };
                daemon::composition::RuntimeStores::new(
                    stores,
                    #[cfg(feature = "scripts")]
                    scripts,
                    #[cfg(feature = "cron")]
                    None,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    doctors,
                    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
                    ai_drain,
                )
            },
        )),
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
    match {{project-name | replace: "-", "_"}}_cli::parse(&args) {
        Ok({{project-name | replace: "-", "_"}}_cli::Command::Op(operation)) => {
            let (_code, text) = {{project-name | replace: "-", "_"}}_cli::execute(operation).await;
            serde_json::from_str(&text).expect("cli json")
        }
        Ok({{project-name | replace: "-", "_"}}_cli::Command::DaemonStart { .. })
        | Ok({{project-name | replace: "-", "_"}}_cli::Command::Help { .. }) => {
            panic!("expected a report-only operation")
        }
        Err(error) => panic!("unexpected CLI parse failure: {error}"),
    }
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

fn assert_widget_error(body: &Value, code: &str, class: &str) {
    assert_eq!(body["ok"], false);
    assert!(body["data"].is_null());
    assert_eq!(body["error"]["code"], code);
    assert_eq!(body["error"]["class"], class);
    assert!(body["error"]["message"].is_string());
    assert!(body["error"]["hints"].as_array().is_some_and(|hints| !hints.is_empty()));
}
