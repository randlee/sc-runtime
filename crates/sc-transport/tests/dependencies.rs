//! Executable guard for the default and server dependency graphs.

use std::collections::BTreeSet;
use std::io::{Read, Seek};
use std::process::Stdio;
#[path = "common/hang_guard.rs"]
mod hang_guard;
use tokio::process::Command;

const FORBIDDEN: &[&str] = &[
    "sc-observability",
    "sc-observability-types",
    "sc-observability-otlp",
    "sc-command",
    "sc-config",
    "sc-runtime",
    "sc-runtime-db-sqlite",
    "sc-cron",
    "hyperlocal",
    "rustls",
    "rustls-webpki",
    "hyper-rustls",
    "aws-lc-rs",
    "aws-lc-sys",
];

#[tokio::test]
async fn cargo_tree_matches_the_allowed_graph() {
    let default_tree = cargo_tree(&[]).await;
    assert_absent(&default_tree, FORBIDDEN);
    assert_absent(&default_tree, &["axum"]);
    assert_eq!(
        direct_names(&cargo_tree(&["--depth", "1"]).await),
        BTreeSet::from([
            "reqwest".to_owned(),
            "serde".to_owned(),
            "serde_json".to_owned(),
            "tokio".to_owned(),
        ])
    );

    let server_tree = cargo_tree(&["--features", "server"]).await;
    assert_absent(&server_tree, FORBIDDEN);
    assert!(
        server_tree.lines().any(|line| line.starts_with("axum ")),
        "{server_tree}"
    );
    assert_eq!(
        direct_names(&cargo_tree(&["--depth", "1", "--features", "server"]).await),
        BTreeSet::from([
            "axum".to_owned(),
            "reqwest".to_owned(),
            "serde".to_owned(),
            "serde_json".to_owned(),
            "tokio".to_owned(),
        ])
    );
}

async fn cargo_tree(extra: &[&str]) -> String {
    let target = std::env::temp_dir().join(format!(
        "sc-transport-tree-{}-{}",
        std::process::id(),
        extra.join("_").replace('-', "_")
    ));
    let mut command = Command::new(env!("CARGO"));
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("CARGO_TARGET_DIR", &target)
        .args([
            "tree",
            "-p",
            "sc-transport",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--locked",
            "--offline",
        ])
        .args(extra);
    let mut stdout = tempfile::tempfile().expect("cargo tree stdout");
    let mut stderr = tempfile::tempfile().expect("cargo tree stderr");
    command
        .kill_on_drop(true)
        .stdout(Stdio::from(stdout.try_clone().expect("clone stdout")))
        .stderr(Stdio::from(stderr.try_clone().expect("clone stderr")));
    let result = tokio::time::timeout(hang_guard::HANG_GUARD, command.status()).await;
    let read_captured = |file: &mut std::fs::File| {
        file.rewind().expect("rewind cargo tree output");
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .expect("read cargo tree output");
        bytes
    };
    let stdout = read_captured(&mut stdout);
    let stderr = read_captured(&mut stderr);
    let status = result
        .unwrap_or_else(|_| {
            panic!(
                "cargo tree {extra:?} hung; stdout: {}; stderr: {}",
                String::from_utf8_lossy(&stdout),
                String::from_utf8_lossy(&stderr)
            )
        })
        .unwrap_or_else(|err| panic!("spawn cargo tree: {err}"));
    assert!(
        status.success(),
        "cargo tree {extra:?} failed\n{}",
        String::from_utf8_lossy(&stderr)
    );
    String::from_utf8(stdout).unwrap_or_else(|err| panic!("cargo tree utf-8: {err}"))
}

fn direct_names(tree: &str) -> BTreeSet<String> {
    tree.lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "sc-transport")
        .map(str::to_owned)
        .collect()
}

fn assert_absent(tree: &str, names: &[&str]) {
    for line in tree.lines() {
        for name in names {
            let prefix = format!("{name} ");
            assert!(
                !line.starts_with(&prefix),
                "forbidden crate {name} in `{line}`"
            );
        }
    }
}
