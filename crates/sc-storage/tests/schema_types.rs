//! Schema values preserve owner, version and per-engine create statements.
use sc_storage::{SchemaSpec, StorageEngine};

fn spec() -> SchemaSpec {
    SchemaSpec::new("example", "3")
        .add_create_statement(StorageEngine::Sqlite, "CREATE TABLE t (id INTEGER)")
        .add_create_statement(StorageEngine::Sqlite, "CREATE INDEX t_id ON t (id)")
        .add_create_statement(StorageEngine::Postgres, "CREATE TABLE t (id BIGINT)")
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
fn cloning_preserves_the_schema_description() {
    let original = spec();
    let cloned = original.clone();
    assert_eq!(original.owner(), cloned.owner());
    assert_eq!(original.target_version(), cloned.target_version());
    assert_eq!(
        original.create_statements(StorageEngine::Sqlite),
        cloned.create_statements(StorageEngine::Sqlite)
    );
}
