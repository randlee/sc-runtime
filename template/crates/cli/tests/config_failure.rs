//! Configuration failures are reported before contacting a daemon.

use std::process::Command;

#[test]
fn malformed_config_is_stderr_and_missing_config_uses_default_transport() {
    let invalid = tempfile::tempdir().expect("temporary cwd");
    std::fs::create_dir(invalid.path().join("config")).expect("config dir");
    std::fs::write(invalid.path().join("config/default.json"), "{").expect("malformed config");
    let run = |cwd: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_{{project-name}}"))
            .current_dir(cwd)
            .env_remove("SC_ENDPOINT")
            .args([
                "--endpoint",
                "invalid-endpoint",
                "widget",
                "get",
                "--id",
                "item",
            ])
            .output()
            .expect("run CLI")
    };
    let result = run(invalid.path());
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).starts_with("CFG.PARSE "));

    let empty = tempfile::tempdir().expect("empty cwd");
    let result = run(empty.path());
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("TRANSPORT.INVALID_ENDPOINT"));
}
