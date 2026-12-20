mod tbls {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../schema/tests/support/tbls.rs"
    ));
}

#[tokio::test]
async fn membership_matches_migrated_schema() {
    if !live_database_enabled() {
        return;
    }
    let binary = tbls::executable();
    let db = Ephemeral::create().await.expect("ephemeral database");
    let url = db.url();
    let store = open(&OpenConfig::mysql(url.clone()))
        .await
        .expect("open migrated mysql store");
    let disagreements = tbls::disagreements(&binary, &url, "mysql");
    drop(store);
    db.close().await;
    assert!(disagreements.is_empty(), "{disagreements:?}");
}
