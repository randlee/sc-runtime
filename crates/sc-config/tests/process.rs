#[path = "support/mod.rs"]
mod support;

use tokio::process::Command;

use serde_json::json;
use support::{TempDir, write_file};

#[test]
fn child_entry() {
    if std::env::var_os("SC_CONFIG_TEST_CHILD").is_none() {
        return;
    }
    let result = (|| -> Result<serde_json::Value, String> {
        let mode = std::env::var("SC_CONFIG_TEST_MODE").map_err(|err| err.to_string())?;
        let app = sc_config::AppName::new("my-app").map_err(|err| err.to_string())?;
        match mode.as_str() {
            "load" => sc_config::load(app).map_err(|err| err.to_string()),
            "loader" => {
                let directory =
                    std::env::var_os("SC_CONFIG_TEST_DIR").ok_or("missing directory")?;
                let loader = sc_config::Loader::new(app, directory.into(), Vec::new());
                loader.load().map_err(|err| err.to_string())
            }
            _ => Err(format!("unknown mode {mode}")),
        }
    })();
    match result {
        Ok(value) => println!("@@sc-config-child@@{value}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}

fn child_value(output: &[u8]) -> serde_json::Value {
    let text = std::str::from_utf8(output).unwrap();
    let line = text
        .lines()
        .find_map(|line| {
            line.split_once("@@sc-config-child@@")
                .map(|(_, value)| value)
        })
        .expect("child output missing");
    serde_json::from_str(line).unwrap()
}

fn helper(current_dir: &std::path::Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .kill_on_drop(true)
        .env_clear()
        .current_dir(current_dir)
        .args(["--exact", "child_entry", "--nocapture", "--test-threads=1"])
        .env("SC_CONFIG_TEST_CHILD", "1");
    for name in ["PATH", "SYSTEMROOT", "SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

#[tokio::test]
async fn load_reads_the_child_directory_and_environment() {
    let dir = TempDir::new();
    let config = dir.path().join("config");
    std::fs::create_dir(&config).unwrap();
    write_file(&config, "default.json", r#"{"a":0}"#);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(1800),
        helper(dir.path())
            .env("MY_APP__A", "1")
            .env("SC_CONFIG_TEST_MODE", "load")
            .output(),
    )
    .await
    .expect("child process hang guard")
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = child_value(&output.stdout);
    assert_eq!(value, json!({"a": 1}));
}

#[tokio::test]
async fn loader_ignores_the_process_environment() {
    let dir = TempDir::new();
    let config = TempDir::new();
    write_file(config.path(), "default.json", r#"{"a":0}"#);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(1800),
        helper(dir.path())
            .env("MY_APP__A", "1")
            .env("SC_CONFIG_TEST_MODE", "loader")
            .env("SC_CONFIG_TEST_DIR", config.path())
            .output(),
    )
    .await
    .expect("child process hang guard")
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = child_value(&output.stdout);
    assert_eq!(value, json!({"a": 0}));
}
