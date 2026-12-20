#[path = "../../schema/tests/support/tbls.rs"]
mod tbls;

#[tokio::test]
async fn membership_matches_migrated_schema() {
    let root = tempfile::tempdir().expect("temporary SQLite directory");
    let path = root.path().join("widgets.db");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("open migrated SQLite store");
    let json = tbls::tbls_json("sqlite", &format!("sqlite://{}", path.display()));
    let disagreements = tbls::disagreements(&json, "sqlite");
    assert!(disagreements.is_empty(), "{disagreements:?}");
    tbls::schema_bless("sqlite", &json);
    drop(store);
}

#[tokio::test]
async fn snapshot_is_location_independent() {
    let first = tempfile::tempdir().expect("first directory");
    let second = tempfile::tempdir().expect("second directory");
    let first_path = first.path().join("first.db");
    let second_path = second.path().join("second.db");
    let first_store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&first_path))
        .await
        .expect("first migrated store");
    let second_store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&second_path))
        .await
        .expect("second migrated store");
    let first_json = tbls::tbls_json("sqlite", &format!("sqlite://{}", first_path.display()));
    let second_json = tbls::tbls_json("sqlite", &format!("sqlite://{}", second_path.display()));
    assert_eq!(first_json, second_json);
    drop((first_store, second_store));
}

#[tokio::test]
async fn tbls_tables_and_columns_have_descriptions() {
    let root = tempfile::tempdir().expect("temporary directory");
    let path = root.path().join("widgets.db");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("migrated store");
    let json = tbls::tbls_json("sqlite", &format!("sqlite://{}", path.display()));
    assert_eq!(tbls::description_errors(&json), Vec::<String>::new());
    let mut missing: serde_json::Value = serde_json::from_str(&json).expect("tbls JSON");
    missing["tables"][0]["comment"] = serde_json::json!("");
    missing["tables"][0]["columns"][0]["comment"] = serde_json::Value::Null;
    assert_eq!(
        tbls::description_errors(&missing.to_string()),
        ["table widgets", "column widgets.id"]
    );
    drop(store);
}

#[tokio::test]
async fn schema_check_fails_on_unblessed_migration() {
    use sqlx::Connection;
    let root = tempfile::tempdir().expect("temporary directory");
    let path = root.path().join("widgets.db");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("migrated store");
    let dsn = format!("sqlite://{}", path.display());
    let original = tbls::tbls_json("sqlite", &dsn);
    let snapshot = root.path().join("sqlite.tbls.json");
    std::fs::write(&snapshot, original).expect("baseline snapshot");
    let migrations = root.path().join("migrations");
    std::fs::create_dir(&migrations).expect("migration directory");
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/0001_widgets.sql"),
        migrations.join("0001_widgets.sql"),
    )
    .expect("original migration");
    std::fs::write(
        migrations.join("0002_planted.sql"),
        "CREATE TABLE planted (id TEXT NOT NULL);\n",
    )
    .expect("planted migration");
    let mut connection = sqlx::SqliteConnection::connect(&dsn)
        .await
        .expect("migration connection");
    sqlx::migrate::Migrator::new(migrations.as_path())
        .await
        .expect("migration files")
        .run_direct(None, &mut connection, false)
        .await
        .expect("apply planted migration");
    connection
        .close()
        .await
        .expect("close migration connection");
    let changed = tbls::tbls_json("sqlite", &dsn);
    assert_eq!(
        tbls::compare_snapshot("sqlite", &snapshot, &changed),
        Err("SCHEMA.STALE: sqlite schema differs".to_owned())
    );
    drop(store);
}
