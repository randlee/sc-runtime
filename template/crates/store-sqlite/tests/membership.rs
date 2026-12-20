#[path = "../../schema/tests/support/tbls.rs"]
mod tbls;

#[tokio::test]
async fn membership_matches_migrated_schema() {
    let binary = tbls::executable();
    let root = tempfile::tempdir().expect("temporary SQLite directory");
    let path = root.path().join("widgets.db");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("open migrated SQLite store");
    let disagreements =
        tbls::disagreements(&binary, &format!("sqlite://{}", path.display()), "sqlite");
    assert!(disagreements.is_empty(), "{disagreements:?}");
    drop(store);
}
