//! REQ-STO-0007 acceptance: a spec with statements for two engines and two steps.
use sc_storage::{SchemaSpec, StorageEngine, UpgradeStep};

fn spec() -> SchemaSpec {
    SchemaSpec::new("example", "3")
        .add_create_statement(StorageEngine::Sqlite, "CREATE TABLE t (id INTEGER)")
        .add_create_statement(StorageEngine::Sqlite, "CREATE INDEX t_id ON t (id)")
        .add_create_statement(StorageEngine::Postgres, "CREATE TABLE t (id BIGINT)")
        .add_upgrade_step(
            UpgradeStep::new("1", "2")
                .add_statement(StorageEngine::Sqlite, "ALTER TABLE t ADD COLUMN a TEXT")
                .add_statement(StorageEngine::Postgres, "ALTER TABLE t ADD COLUMN a TEXT"),
        )
        .add_upgrade_step(
            UpgradeStep::new("2", "3").add_statement(StorageEngine::Sqlite, "DROP INDEX t_id"),
        )
}

#[test]
fn spec_carries_owner_target_and_per_engine_create_statements() {
    let spec = spec();
    assert_eq!(spec.owner(), "example");
    assert_eq!(spec.target_version(), "3");
    assert_eq!(
        spec.create_statements(StorageEngine::Sqlite),
        Some(
            &[
                "CREATE TABLE t (id INTEGER)".to_owned(),
                "CREATE INDEX t_id ON t (id)".to_owned()
            ][..]
        )
    );
    assert_eq!(
        spec.create_statements(StorageEngine::Postgres),
        Some(&["CREATE TABLE t (id BIGINT)".to_owned()][..])
    );
    assert_eq!(spec.create_statements(StorageEngine::MySql), None);
}

#[test]
fn spec_carries_upgrade_steps_in_order() {
    let spec = spec();
    let steps = spec.upgrade_steps();
    assert_eq!(steps.len(), 2);
    assert_eq!((steps[0].from_version(), steps[0].to_version()), ("1", "2"));
    assert_eq!((steps[1].from_version(), steps[1].to_version()), ("2", "3"));
    assert_eq!(
        steps[0].statements(StorageEngine::Postgres),
        Some(&["ALTER TABLE t ADD COLUMN a TEXT".to_owned()][..])
    );
    assert_eq!(
        steps[1].statements(StorageEngine::Sqlite),
        Some(&["DROP INDEX t_id".to_owned()][..])
    );
    assert_eq!(steps[1].statements(StorageEngine::Postgres), None);
    assert_eq!(steps[1].statements(StorageEngine::MySql), None);
}

#[test]
fn spec_clones_and_compares_by_value() {
    assert_eq!(spec(), spec().clone());
    assert_ne!(spec(), SchemaSpec::new("other", "3"));
}
