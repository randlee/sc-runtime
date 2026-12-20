// Compare one live migrated store to the shared membership file.
use schema::{EngineMembership, Membership};
use std::{collections::BTreeSet, ffi::OsString, process::Command};

#[path = "../common/membership_toml.rs"]
mod membership_toml;

pub(super) fn executable() -> OsString {
    let binary = std::env::var_os("SC_TBLS").unwrap_or_else(|| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates directory")
            .parent()
            .expect("workspace directory")
            .join("tools/bin/tbls")
            .into_os_string()
    });
    let version = Command::new(&binary)
        .arg("version")
        .output()
        .expect("TBLS.MISSING: could not run the SC_TBLS executable");
    assert!(
        version.status.success(),
        "TBLS.MISSING: SC_TBLS is not a working tbls executable"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory")
        .parent()
        .expect("workspace directory");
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates directory")
        .parent()
        .expect("workspace directory");
    let config = root
        .join("schema")
        .join(schema::STORE_NAME)
        .join(".tbls.yml");
    let output = Command::new(binary)
        .args(["out", "--format", "json", "-c"])
        .arg(config)
        .args(["--dsn", dsn])
        .output()
        .expect("TBLS.MISSING: could not run the SC_TBLS executable");
    assert!(
        output.status.success(),
        "tbls out failed for {engine} ({}): stdout: {}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout).replace(dsn, "<redacted>"),
        String::from_utf8_lossy(&output.stderr).replace(dsn, "<redacted>")
    );
    let json = String::from_utf8(output.stdout).expect("tbls JSON must be UTF-8");
    // Server version describes the host, not the schema; preserve all other bytes.
    without_database_version(&json).expect("tbls driver.database_version")
}

// Use serde's JSON parser to find object-value boundaries; only the selected
// member and its required comma are removed from tbls's original formatting.
fn object_field(object: &str, wanted: &str) -> Option<(usize, usize, usize, usize)> {
    fn whitespace(bytes: &[u8], mut index: usize) -> usize {
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        index
    }
    fn value<T: serde::de::DeserializeOwned>(s: &str, index: usize) -> Option<(T, usize)> {
        let mut stream = serde_json::Deserializer::from_str(s.get(index..)?).into_iter::<T>();
        let parsed = stream.next()?.ok()?;
        Some((parsed, index + stream.byte_offset()))
    }
    let bytes = object.as_bytes();
    let mut index = whitespace(bytes, 0);
    if bytes.get(index) != Some(&b'{') {
        return None;
    }
    index += 1;
    let mut previous_comma = None;
    loop {
        index = whitespace(bytes, index);
        if bytes.get(index) == Some(&b'}') {
            return None;
        }
        let key_start = index;
        let (key, end) = value::<String>(object, index)?;
        index = whitespace(bytes, end);
        if bytes.get(index) != Some(&b':') {
            return None;
        }
        index = whitespace(bytes, index + 1);
        let value_start = index;
        let (_, value_end) = value::<serde_json::Value>(object, index)?;
        index = whitespace(bytes, value_end);
        let delimiter = *bytes.get(index)?;
        if delimiter != b',' && delimiter != b'}' {
            return None;
        }
        if key == wanted {
            let remove_start = previous_comma.unwrap_or(key_start);
            let remove_end = if previous_comma.is_none() && delimiter == b',' {
                index + 1
            } else {
                value_end
            };
            return Some((value_start, value_end, remove_start, remove_end));
        }
        if delimiter == b'}' {
            return None;
        }
        previous_comma = Some(index);
        index += 1;
    }
}

fn without_database_version(json: &str) -> Option<String> {
    let _: serde_json::Value = serde_json::from_str(json).ok()?;
    let (start, end, _, _) = object_field(json, "driver")?;
    let (_, _, remove_start, remove_end) = object_field(json.get(start..end)?, "database_version")?;
    let mut result = json.to_owned();
    result.replace_range(start + remove_start..start + remove_end, "");
    let _: serde_json::Value = serde_json::from_str(&result).ok()?;
    Some(result)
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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates")
        .parent()
        .expect("workspace");
    let snapshot = root
        .join("schema")
        .join(schema::STORE_NAME)
        .join(format!("{engine}.tbls.json"));
    match mode.as_str() {
        "bless" => std::fs::write(&snapshot, json).expect("write schema snapshot"),
        "check" => {
            let scratch = std::path::PathBuf::from(
                std::env::var_os("SC_SCHEMA_TMP").expect("temporary snapshot directory"),
            );
            let generated = scratch.join(format!("{engine}.tbls.json"));
            std::fs::write(&generated, json).expect("write temporary schema snapshot");
            compare_snapshot(engine, &snapshot, json).unwrap_or_else(|error| panic!("{error}"));
        }
        _ => panic!("SCHEMA.INVALID_MODE: {mode}"),
    }
}

#[cfg(test)]
mod normalization_tests {
    use super::without_database_version;

    #[test]
    fn removes_only_driver_version_and_required_comma() {
        let input = "{\n  \"name\": \"database_version\",\n  \"driver\": {\n    \"name\": \"sqlite\",\n    \"database_version\": \"3.54.1\"\n  }\n}\n";
        let expected = "{\n  \"name\": \"database_version\",\n  \"driver\": {\n    \"name\": \"sqlite\"\n  }\n}\n";
        assert_eq!(without_database_version(input).as_deref(), Some(expected));
        let first = r#"{ "driver": {"database_version":"x", "name":"pg"}, "other": 1 }"#;
        let expected_first = r#"{ "driver": { "name":"pg"}, "other": 1 }"#;
        assert_eq!(
            without_database_version(first).as_deref(),
            Some(expected_first)
        );
        let middle = r#"{"driver":{"name":"pg","database_version":"16","meta":{"database_version":"keep"}}}"#;
        let expected_middle = r#"{"driver":{"name":"pg","meta":{"database_version":"keep"}}}"#;
        assert_eq!(
            without_database_version(middle).as_deref(),
            Some(expected_middle)
        );
        assert!(without_database_version(r#"{"driver":{"name":"pg"}}"#).is_none());
    }
}
