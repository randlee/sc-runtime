// Compare one live migrated store to the shared membership file.
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    process::Command,
};

#[path = "../common/membership_toml.rs"]
mod membership_toml;

pub(super) fn executable() -> OsString {
    let binary =
        std::env::var_os("SC_TBLS").expect("TBLS.MISSING: set SC_TBLS to the tbls executable");
    let version = Command::new(&binary)
        .arg("version")
        .output()
        .expect("TBLS.MISSING: could not run the SC_TBLS executable");
    assert!(
        version.status.success(),
        "TBLS.MISSING: SC_TBLS is not a working tbls executable"
    );
    binary
}

pub(super) fn disagreements(binary: &OsStr, dsn: &str, engine: &str) -> Vec<String> {
    let output = Command::new(binary)
        .args(["out", "-t", "json"])
        .env("TBLS_DSN", dsn)
        .output()
        .expect("TBLS.MISSING: could not run the SC_TBLS executable");
    assert!(
        output.status.success(),
        "tbls out failed for {engine}: {}",
        output.status
    );
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).expect("tbls JSON");
    let mut actual = BTreeSet::new();
    for table in document["tables"].as_array().expect("tbls tables") {
        let name = table["name"].as_str().expect("tbls table name");
        let name = name.rsplit('.').next().expect("unqualified name");
        let kind = table["type"].as_str().expect("tbls table type");
        if name == "_sqlx_migrations"
            || name.starts_with("sqlite_")
            || kind.to_ascii_lowercase().contains("view")
        {
            continue;
        }
        actual.insert(name.to_owned());
        for column in table["columns"].as_array().expect("tbls columns") {
            let column = column["name"].as_str().expect("tbls column name");
            actual.insert(format!("{name}.{column}"));
        }
    }
    membership_toml::membership_from_toml(include_str!("../../membership.toml"))
        .expect("membership.toml")
        .disagreements(engine, &actual)
}
