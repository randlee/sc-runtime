// Compare one live migrated store to the shared membership file.
use schema::{EngineMembership, Membership};
use std::{collections::BTreeSet, ffi::OsString, process::Command};

#[path = "../common/membership_toml.rs"]
mod membership_toml;

fn executable() -> OsString {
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

pub(super) fn assert_membership(dsn: &str, engine: &str) {
    let output = Command::new(executable())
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
    let membership = configured_membership();
    let mismatches = disagreements(&membership, engine, &actual);
    assert!(mismatches.is_empty(), "{engine}: {mismatches:?}");
}

pub(super) fn configured_membership() -> Membership {
    membership_toml::membership_from_toml(include_str!("../../membership.toml"))
        .expect("membership.toml")
}

/// Lists unexpected and missing names against the migrated schema of one engine.
#[must_use]
pub(super) fn disagreements(
    membership: &Membership,
    engine: &str,
    actual: &BTreeSet<String>,
) -> Vec<String> {
    let side = membership.only_in().get(engine);
    let tables: BTreeSet<_> = membership
        .shared()
        .iter()
        .chain(side.into_iter().flat_map(EngineMembership::tables))
        .map(String::as_str)
        .collect();
    let columns = side
        .into_iter()
        .flat_map(EngineMembership::columns)
        .map(String::as_str);
    let required: BTreeSet<_> = tables.iter().copied().chain(columns).collect();
    let foreign_columns: BTreeSet<_> = membership
        .only_in()
        .iter()
        .filter(|(owner, _)| owner.as_str() != engine)
        .flat_map(|(_, membership)| membership.columns())
        .map(String::as_str)
        .collect();
    let unexpected = actual
        .iter()
        .filter(|name| {
            let table = name
                .split_once('.')
                .map_or(name.as_str(), |(table, _)| table);
            !tables.contains(table)
                || (foreign_columns.contains(name.as_str()) && !required.contains(name.as_str()))
        })
        .map(|name| format!("unexpected: {name}"));
    unexpected
        .chain(
            required
                .iter()
                .copied()
                .filter(|name| !actual.contains(*name))
                .map(|name| format!("missing: {name}")),
        )
        .collect()
}
