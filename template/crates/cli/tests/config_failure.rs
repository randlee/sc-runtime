//! Configuration failures are reported before contacting a daemon.

use hexide_testing::{child, declared_env, output_guarded};

#[test]
fn malformed_config_is_stderr_and_missing_config_uses_default_transport() {
    let environment = declared_env(&["SYSTEMROOT"]);
    let invalid = tempfile::tempdir().expect("temporary cwd");
    std::fs::create_dir(invalid.path().join("config")).expect("config dir");
    std::fs::write(invalid.path().join("config/default.json"), "{").expect("malformed config");
    let run = |cwd: &std::path::Path, json: bool| {
        let mut command = child(env!("CARGO_BIN_EXE_{{project-name}}"), &environment);
        if json {
            command.arg("--json");
        }
        command.current_dir(cwd).args([
            "--endpoint",
            "invalid-endpoint",
            "widget",
            "get",
            "--id",
            "item",
        ]);
        output_guarded(command, &cwd)
    };
    let result = run(invalid.path(), true);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&result.stderr).expect("sc-error JSON");
    assert_eq!(error["code"], "CFG.PARSE");
    assert!(error.get("ok").is_none());
    assert_eq!(
        result.status.code(),
        Some(i32::from(sc_error_cli::exit_code_for_class(
            error["class"].as_str().expect("class"),
            sc_error_cli::DEFAULT_EXIT
        )))
    );

    let plain = run(invalid.path(), false);
    let mut expected = format!("{}\n", error["message"].as_str().expect("message"));
    for hint in error["hints"].as_array().expect("hints") {
        expected.push_str(hint.as_str().expect("hint"));
        expected.push('\n');
    }
    assert_eq!(String::from_utf8(plain.stderr).expect("stderr"), expected);

    let empty = tempfile::tempdir().expect("empty cwd");
    let result = run(empty.path(), false);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("TRANSPORT.INVALID_ENDPOINT"));
}
