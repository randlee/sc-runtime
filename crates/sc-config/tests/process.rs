use super::support;

use std::process::Command;

use serde_json::json;
use support::{TempDir, write_file};

use hexide_testing::{child, declared_env, output_guarded};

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
    let exe = std::env::current_exe().unwrap();
    let mut environment = declared_env(if cfg!(windows) {
        &["SYSTEMROOT", "SystemRoot", "WINDIR"]
    } else {
        &[]
    });
    environment.insert("SC_CONFIG_TEST_CHILD".into(), "1".into());
    let mut command = child(exe.to_str().unwrap(), &environment);
    command.current_dir(current_dir).args([
        "--exact",
        "test_config::process::child_entry",
        "--nocapture",
        "--test-threads=1",
    ]);
    command
}

#[test]
fn load_reads_the_child_directory_and_environment() {
    let dir = TempDir::new();
    let config = dir.path().join("config");
    std::fs::create_dir(&config).unwrap();
    write_file(&config, "default.json", r#"{"a":0}"#);
    let mut command = helper(dir.path());
    command
        .env("MY_APP__A", "1")
        .env("SC_CONFIG_TEST_MODE", "load");
    let output = output_guarded(command, &dir.path());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = child_value(&output.stdout);
    assert_eq!(value, json!({"a": 1}));
}

#[test]
fn loader_ignores_the_process_environment() {
    let dir = TempDir::new();
    let config = TempDir::new();
    write_file(config.path(), "default.json", r#"{"a":0}"#);
    let mut command = helper(dir.path());
    command
        .env("MY_APP__A", "1")
        .env("SC_CONFIG_TEST_MODE", "loader")
        .env("SC_CONFIG_TEST_DIR", config.path());
    let output = output_guarded(command, &config.path());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = child_value(&output.stdout);
    assert_eq!(value, json!({"a": 0}));
}
