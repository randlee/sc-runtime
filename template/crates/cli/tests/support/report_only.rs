//! Core report-only projection with a declared CLI outcome, without a socket.
//! Actual TransportError mapping remains covered by the Unix missing-UDS test.

use super::*;

#[tokio::test]
async fn report_only_keeps_an_injected_daemon_down_report() {
    let endpoint = "tcp:127.0.0.1:0";
    let action = format!("run {APP_NAME} daemon start");
    let operation = OpError::from_transport_strings(
        sc_transport::CODE_DAEMON_NOT_RUNNING,
        endpoint,
        "controlled refusal",
        Some(&action),
    );
    let failure: Envelope<Value> = Envelope::failure(operation);
    let report = serde_json::to_string(&failure).expect("failure report");
    let args = [
        "--json".into(),
        "--endpoint".into(),
        endpoint.into(),
        "widget".into(),
        "get".into(),
        "--id".into(),
        "absent".into(),
    ];
    let command = parse(&args).expect("parse");
    assert!(!matches!(
        command.command,
        CliCommand::Daemon {
            action: DaemonAction::Start
        }
    ));
    let called = std::cell::Cell::new(false);
    let (code, text) = execute_inner(command, async |flag, path, body, json| {
        called.set(true);
        assert_eq!(flag, Some(endpoint));
        assert_eq!(path, api_types::WIDGET_GET_PATH);
        assert_eq!(
            serde_json::to_value(body).expect("request"),
            serde_json::json!({"id":"absent"})
        );
        assert!(json);
        Ok(Reply::Report(ExitCode::from(1), report))
    })
    .await
    .expect("configured command");
    assert!(
        called.get(),
        "the parsed request reached the injected sender"
    );
    assert_eq!(code, ExitCode::from(1));
    let body: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(body["ok"], false);
    assert!(body["data"].is_null());
    assert_eq!(body["version"], "1");
    assert_eq!(body["error"]["code"], "DAEMON.NOT_RUNNING");
    assert_eq!(body["error"]["kind"], "unavailable");
    assert_eq!(body["error"]["message"], "the daemon is not running");
    assert_eq!(body["error"]["suggested_action"], action);
    assert_eq!(body["error"]["details"]["endpoint"], endpoint);
    assert_eq!(body["error"]["details"]["cause"], "controlled refusal");
    assert!(matches!(
        parse(&["daemon".into(), "start".into()]).expect("start"),
        CliArgs {
            json: false,
            command: CliCommand::Daemon {
                action: DaemonAction::Start
            },
            ..
        }
    ));
    let binary = daemon_binary().expect("binary");
    assert!(
        binary
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == format!("{APP_NAME}-daemon"))
    );
}
