//! Core report-only projection with a declared CLI outcome, without a socket.
//! Actual TransportError mapping remains covered by the Unix missing-UDS test.

use super::*;

#[tokio::test]
async fn failed_envelope_without_a_class_uses_default_status() {
    let operation = Operation {
        path: "/ops/widget.get".into(),
        body: serde_json::json!({"id": "item"}),
        endpoint: None,
        json: true,
        extension: None,
    };
    let failure = serde_json::json!({"ok": false, "error": {"message": "failure"}});
    let expected = failure.clone();
    let (code, text) = execute_inner(operation, async |_, _, _, _| {
        Ok(Reply::Value(failure.clone()))
    })
    .await
    .expect("operation");
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(
        serde_json::from_str::<Value>(&text).expect("envelope"),
        expected
    );
}

#[tokio::test]
async fn failed_envelope_uses_error_class_status() {
    let operation = Operation {
        path: "/ops/widget.get".into(),
        body: serde_json::json!({"id": "item"}),
        endpoint: None,
        json: true,
        extension: None,
    };
    let failure = serde_json::json!({"ok": false, "error": {"class": "ARGUMENT"}});
    let (code, _) = execute_inner(operation, async |_, _, _, _| {
        Ok(Reply::Value(failure.clone()))
    })
    .await
    .expect("operation");
    assert_eq!(code, ExitCode::from(2));
}

#[tokio::test]
async fn report_only_keeps_an_injected_daemon_down_report() {
    let endpoint = "tcp:127.0.0.1:0";
    let action = format!("run {APP_NAME} daemon start");
    let operation = sc_error::Error::from_code(
        sc_transport::codes::DAEMON_NOT_RUNNING,
        "the daemon is not running",
    )
    .with_field("endpoint", endpoint)
    .with_field("cause", "controlled refusal")
    .with_field("action", action.clone())
    .with_hint(action.clone());
    let failure: Envelope<Value> = Err(operation).into();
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
    let Command::Op(command) = command else {
        panic!("expected a report-only operation");
    };
    let called = std::cell::Cell::new(false);
    let (code, text) = execute_inner(command, async |flag, path, body, json| {
        called.set(true);
        assert_eq!(flag, Some(endpoint));
        assert_eq!(
            path,
            sc_command::op_path(api_types::WIDGET_GET.as_str()).unwrap()
        );
        assert_eq!(
            serde_json::to_value(body).expect("request"),
            serde_json::json!({"id":"absent"})
        );
        assert!(json);
        Ok(Reply::Report(ExitCode::from(1), report.clone()))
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
    assert_eq!(body["error"]["class"], "UNAVAILABLE");
    assert_eq!(body["error"]["message"], "the daemon is not running");
    assert_eq!(body["error"]["hints"][0], action);
    assert_eq!(body["error"]["details"]["endpoint"], endpoint);
    assert_eq!(body["error"]["details"]["cause"], "controlled refusal");
    assert!(matches!(
        parse(&["daemon".into(), "start".into()]).expect("start"),
        Command::DaemonStart { json: false }
    ));
    let binary = daemon_binary().expect("binary");
    assert!(
        binary
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == format!("{APP_NAME}-daemon"))
    );
}

#[tokio::test]
async fn extension_registry_dispatches_and_writes_without_ai() {
    let _guard = hexide_testing::HangGuard::new();
    fn handle<'a>(
        matches: &'a clap::ArgMatches,
        output: &'a mut dyn std::io::Write,
    ) -> ExtensionResult<'a> {
        Box::pin(async move {
            let value = matches
                .subcommand_matches("echo")
                .expect("echo")
                .get_one::<String>("value")
                .expect("value");
            writeln!(output, "{value}").expect("write");
            output.flush().expect("flush");
            Ok(ExitCode::SUCCESS)
        })
    }
    let registry = vec![Extension {
        command: clap::Command::new("echo").arg(clap::Arg::new("value").required(true)),
        handler: handle,
    }];
    let matches = extend_command(CliArgs::command(), &registry)
        .try_get_matches_from([APP_NAME, "echo", "controlled"])
        .expect("extension command");
    let mut captured = Vec::new();
    let code = execute_extension(&registry, &matches, &mut captured)
        .await
        .expect("dispatch");
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(captured, b"controlled\n");
}

#[test]
fn doctor_is_a_base_command_with_explicit_skip_names() {
    let args = ["doctor", "--skip", "one,two", "--json"].map(String::from);
    let Command::Op(operation) = parse(&args).expect("doctor without AI") else {
        panic!("doctor is an operation");
    };
    assert_eq!(operation.path, "/ops/system.doctor");
    assert_eq!(operation.body, serde_json::json!({"skip": ["one", "two"]}));
    assert!(operation.json);
    assert!(operation.extension.is_none());
}
