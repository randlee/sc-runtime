// Compare one live migrated store to the shared membership file.
use hexide_testing::{child, declared_env, output_guarded};
use schema::{EngineMembership, Membership};
use std::{collections::BTreeSet, ffi::OsString, path::Path};

fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace directory")
}

#[path = "../common/membership_toml.rs"]
mod membership_toml;

pub(super) fn executable() -> OsString {
    let binary = std::env::var_os("SC_TBLS")
        .unwrap_or_else(|| workspace_root().join("tools/bin/tbls").into_os_string());
    let mut command = child(
        binary.to_str().expect("UTF-8 tbls path"),
        &declared_env(&["PATH", "SYSTEMROOT", "TMPDIR", "TMP", "TEMP"]),
    );
    command.arg("version");
    let version = output_guarded(command, &"TBLS.MISSING: tbls version");
    assert!(
        version.status.success(),
        "TBLS.MISSING: SC_TBLS is not a working tbls executable"
    );
    let root = workspace_root();
    let pin = std::fs::read_to_string(root.join("tools/tbls.toml")).expect("tbls pin");
    let pin: toml::Value = toml::from_str(&pin).expect("valid tbls pin");
    let required = pin["version"].as_str().expect("pinned tbls version");
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        required,
        "TBLS.VERSION_MISMATCH"
    );
    binary
}

/// Runs the pinned tbls against one migrated engine with shared annotations.
pub fn tbls_json(engine: &str, dsn: &str) -> String {
    let binary = executable();
    let root = workspace_root();
    let config = root
        .join("schema")
        .join(schema::STORE_NAME)
        .join(".tbls.yml");
    let mut command = child(
        binary.to_str().expect("UTF-8 tbls path"),
        &declared_env(&["PATH", "SYSTEMROOT", "TMPDIR", "TMP", "TEMP"]),
    );
    command
        .args(["out", "--format", "json", "-c"])
        .arg(config)
        .args(["--dsn", dsn]);
    let output = output_guarded(command, &format!("tbls out for {engine}"));
    assert!(
        output.status.success(),
        "tbls out failed for {engine} ({}): stdout: {}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout).replace(dsn, "<redacted>"),
        String::from_utf8_lossy(&output.stderr).replace(dsn, "<redacted>")
    );
    let json = String::from_utf8(output.stdout).expect("tbls JSON must be UTF-8");
    // The host version is not part of the schema. Canonical JSON has stable formatting.
    without_database_version(&json).expect("tbls driver.database_version")
}

fn without_database_version(json: &str) -> Option<String> {
    let mut document: serde_json::Value = serde_json::from_str(json).ok()?;
    document
        .get_mut("driver")?
        .as_object_mut()?
        .remove("database_version")?;
    document.sort_all_objects();
    Some(format!(
        "{}\n",
        serde_json::to_string_pretty(&document).ok()?
    ))
}

pub(super) fn assert_membership(dsn: &str, engine: &str) {
    let json = tbls_json(engine, dsn);
    let document: serde_json::Value = serde_json::from_str(&json).expect("tbls JSON");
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
    schema_bless(engine, &json);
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

/// All tables and columns in the tbls output must carry descriptions.
pub(super) fn description_errors(json: &str) -> Vec<String> {
    let document: serde_json::Value = serde_json::from_str(json).expect("tbls JSON");
    let mut errors = Vec::new();
    for table in document["tables"].as_array().expect("tbls tables") {
        let name = table["name"].as_str().expect("table name");
        if table["comment"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            errors.push(format!("table {name}"));
        }
        for column in table["columns"].as_array().expect("table columns") {
            let col = column["name"].as_str().expect("column name");
            if column["comment"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
            {
                errors.push(format!("column {name}.{col}"));
            }
        }
    }
    errors
}

pub(super) fn compare_snapshot(
    engine: &str,
    expected: &std::path::Path,
    actual: &str,
) -> Result<(), String> {
    let previous = std::fs::read(expected)
        .map_err(|error| format!("SCHEMA.SNAPSHOT_MISSING: {engine}: {error}"))?;
    if previous != actual.as_bytes() {
        return Err(format!("SCHEMA.STALE: {engine} schema differs"));
    }
    Ok(())
}

pub(super) fn schema_bless(engine: &str, json: &str) {
    let mode = match std::env::var("SC_SCHEMA_MODE") {
        Ok(mode) => mode,
        Err(_) => return,
    };
    let errors = description_errors(json);
    assert!(errors.is_empty(), "missing descriptions: {errors:?}");
    let root = workspace_root();
    let snapshot = root
        .join("schema")
        .join(schema::STORE_NAME)
        .join(format!("{engine}.tbls.json"));
    match mode.as_str() {
        "bless" => std::fs::write(&snapshot, json).expect("write schema snapshot"),
        "check" => {
            compare_snapshot(engine, &snapshot, json).unwrap_or_else(|error| panic!("{error}"))
        }
        _ => panic!("SCHEMA.INVALID_MODE: {mode}"),
    }
}

#[cfg(test)]
mod normalization_tests {
    use super::without_database_version;

    #[test]
    fn canonical_json_removes_only_the_driver_version() {
        let input = r#"{ "name": "database_version", "driver": {"database_version":"16", "name":"pg", "meta":{"database_version":"keep"}} }"#;
        let expected = "{\n  \"driver\": {\n    \"meta\": {\n      \"database_version\": \"keep\"\n    },\n    \"name\": \"pg\"\n  },\n  \"name\": \"database_version\"\n}\n";
        assert_eq!(without_database_version(input).as_deref(), Some(expected));
        assert_eq!(
            without_database_version(&input.replace("16", "99")).as_deref(),
            Some(expected)
        );
        assert!(without_database_version(r#"{"driver":{"name":"pg"}}"#).is_none());
    }
}
