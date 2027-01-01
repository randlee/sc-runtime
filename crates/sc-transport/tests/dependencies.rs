//! Executable guard for the default and server dependency graphs.

use hexide_testing::{child, declared_env, output_guarded};
use std::collections::BTreeSet;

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

#[test]
fn cargo_tree_matches_the_allowed_graph() {
    let default_tree = cargo_tree(&[]);
    assert_absent(&default_tree, FORBIDDEN);
    assert_absent(&default_tree, &["axum"]);
    assert_eq!(
        direct_names(&cargo_tree(&["--depth", "1"])),
        BTreeSet::from([
            "futures".to_owned(),
            "reqwest".to_owned(),
            "sc-error".to_owned(),
            "serde".to_owned(),
            "serde_json".to_owned(),
            "tokio".to_owned(),
        ])
    );

    let server_tree = cargo_tree(&["--features", "server"]);
    assert_absent(&server_tree, FORBIDDEN);
    assert!(
        server_tree.lines().any(|line| line.starts_with("axum ")),
        "{server_tree}"
    );
    assert_eq!(
        direct_names(&cargo_tree(&["--depth", "1", "--features", "server"])),
        BTreeSet::from([
            "axum".to_owned(),
            "futures".to_owned(),
            "reqwest".to_owned(),
            "sc-error".to_owned(),
            "serde".to_owned(),
            "serde_json".to_owned(),
            "tokio".to_owned(),
        ])
    );
}

fn cargo_tree(extra: &[&str]) -> String {
    let target = tempfile::tempdir().expect("cargo target");
    let environment = declared_env(&[
        "CARGO_HOME",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "HOME",
        "PATH",
        "USERPROFILE",
        "SYSTEMROOT",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
    ]);
    let mut command = child(env!("CARGO"), &environment);
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("CARGO_TARGET_DIR", target.path())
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
    let std::process::Output {
        status,
        stdout,
        stderr,
    } = output_guarded(command, &extra);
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
