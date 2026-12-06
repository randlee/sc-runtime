use super::support;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

use serde_json::json;
use support::{TempDir, write_file};

use hexide_testing::HANG_GUARD;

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
        .args([
            "--exact",
            "test_config::process::child_entry",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SC_CONFIG_TEST_CHILD", "1");
    #[cfg(windows)]
    for name in ["SYSTEMROOT", "SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

async fn child_output(command: &mut Command) -> std::process::Output {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn child");
    let mut stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
    let mut captured_stdout = Vec::new();
    let mut captured_stderr = Vec::new();
    let outcome = tokio::time::timeout(HANG_GUARD, async {
        let (status, stdout_result, stderr_result) = tokio::join!(
            child.wait(),
            stdout.read_to_end(&mut captured_stdout),
            stderr.read_to_end(&mut captured_stderr)
        );
        stdout_result.expect("read child stdout");
        stderr_result.expect("read child stderr");
        status.expect("wait for child")
    })
    .await;
    let status = match outcome {
        Ok(status) => status,
        Err(_) => {
            let kill = child.start_kill();
            panic!(
                "child hang guard; kill={kill:?}; stdout={:?}; stderr={:?}",
                String::from_utf8_lossy(&captured_stdout),
                String::from_utf8_lossy(&captured_stderr)
            );
        }
    };
    std::process::Output {
        status,
        stdout: captured_stdout,
        stderr: captured_stderr,
    }
}

#[tokio::test]
async fn load_reads_the_child_directory_and_environment() {
    let dir = TempDir::new();
    let config = dir.path().join("config");
    std::fs::create_dir(&config).unwrap();
    write_file(&config, "default.json", r#"{"a":0}"#);
    let output = child_output(
        helper(dir.path())
            .env("MY_APP__A", "1")
            .env("SC_CONFIG_TEST_MODE", "load"),
    )
    .await;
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
    let output = child_output(
        helper(dir.path())
            .env("MY_APP__A", "1")
            .env("SC_CONFIG_TEST_MODE", "loader")
            .env("SC_CONFIG_TEST_DIR", config.path()),
    )
    .await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = child_value(&output.stdout);
    assert_eq!(value, json!({"a": 0}));
}
