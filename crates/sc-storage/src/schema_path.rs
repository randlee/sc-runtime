//! Engine-neutral search for a complete schema upgrade path.

use std::collections::{BTreeMap, BTreeSet};

use crate::{SchemaSpec, StorageError, StorageErrorKind, UpgradeStep};

/// None means creation; an empty path means the target is already stored.
pub(crate) fn registration<'a>(
    spec: &'a SchemaSpec,
    stored: Option<&str>,
    engine: crate::StorageEngine,
) -> Result<Option<Vec<&'a UpgradeStep>>, StorageError> {
    let Some(version) = stored else {
        // Reject malformed graphs even when creating a fresh owner.
        find_upgrade_path(spec, spec.target_version())?;
        if spec.create_statements(engine).is_none() {
            return Err(schema_mismatch(
                "schema has no create statements for this engine",
            ));
        }
        return Ok(None);
    };
    let steps = find_upgrade_path(spec, version)?;
    if steps.iter().any(|step| step.statements(engine).is_none()) {
        return Err(schema_mismatch(
            "upgrade path has no statements for this engine",
        ));
    }
    Ok(Some(steps))
}

pub(crate) fn find_upgrade_path<'a>(
    spec: &'a SchemaSpec,
    stored_version: &str,
) -> Result<Vec<&'a UpgradeStep>, StorageError> {
    let mut outgoing = BTreeMap::new();
    for step in spec.upgrade_steps() {
        if outgoing.insert(step.from_version(), step).is_some() {
            return Err(schema_mismatch(format!(
                "multiple upgrade steps start at version {}",
                step.from_version()
            )));
        }
    }

    ensure_acyclic(&outgoing)?;

    let target_version = spec.target_version();
    let mut path = Vec::new();
    let mut version = stored_version;
    while version != target_version {
        let Some(step) = outgoing.get(version) else {
            return Err(schema_mismatch(format!(
                "no upgrade path from version {stored_version} to {target_version}"
            )));
        };
        path.push(*step);
        version = step.to_version();
    }
    Ok(path)
}

fn ensure_acyclic<'a>(outgoing: &BTreeMap<&'a str, &'a UpgradeStep>) -> Result<(), StorageError> {
    let mut complete = BTreeSet::new();
    for &start in outgoing.keys() {
        let mut path = BTreeSet::new();
        let mut version = start;
        while !complete.contains(version) {
            if !path.insert(version) {
                return Err(schema_mismatch(format!(
                    "upgrade steps form a cycle through version {version}"
                )));
            }
            let Some(step) = outgoing.get(version) else {
                break;
            };
            version = step.to_version();
        }
        complete.extend(path);
    }
    Ok(())
}

pub(crate) fn schema_mismatch(message: impl Into<String>) -> StorageError {
    StorageError::new(
        StorageErrorKind::SchemaMismatch,
        "STO.SCHEMA_MISMATCH",
        message,
        false,
        "Add a complete, unambiguous upgrade path from the stored version to the target version.",
    )
}

#[cfg(test)]
mod tests {
    use super::find_upgrade_path;
    use crate::{SchemaSpec, StorageEngine, StorageErrorKind, UpgradeStep};

    #[test]
    fn finds_a_three_step_path_without_an_adapter() {
        let spec = SchemaSpec::new("jobs", "4")
            .add_upgrade_step(UpgradeStep::new("1", "2"))
            .add_upgrade_step(UpgradeStep::new("2", "3"))
            .add_upgrade_step(
                UpgradeStep::new("3", "4").add_statement(StorageEngine::Sqlite, "finish"),
            );

        let path = find_upgrade_path(&spec, "1").expect("complete path");
        assert_eq!(
            path.iter()
                .map(|step| (step.from_version(), step.to_version()))
                .collect::<Vec<_>>(),
            [("1", "2"), ("2", "3"), ("3", "4")]
        );
    }

    #[test]
    fn rejects_two_steps_from_one_version() {
        let spec = SchemaSpec::new("jobs", "3")
            .add_upgrade_step(UpgradeStep::new("1", "2"))
            .add_upgrade_step(UpgradeStep::new("1", "3"));

        let error = find_upgrade_path(&spec, "1").expect_err("ambiguous path");
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    }

    #[test]
    fn rejects_a_cycle() {
        let spec = SchemaSpec::new("jobs", "4")
            .add_upgrade_step(UpgradeStep::new("1", "2"))
            .add_upgrade_step(UpgradeStep::new("2", "3"))
            .add_upgrade_step(UpgradeStep::new("3", "2"))
            .add_upgrade_step(UpgradeStep::new("9", "4"));

        let error = find_upgrade_path(&spec, "1").expect_err("cycle");
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    }

    #[test]
    fn rejects_an_unknown_or_newer_stored_version() {
        let spec = SchemaSpec::new("jobs", "3")
            .add_upgrade_step(UpgradeStep::new("1", "2"))
            .add_upgrade_step(UpgradeStep::new("2", "3"));

        let error = find_upgrade_path(&spec, "9").expect_err("unknown stored version");
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    }
}
