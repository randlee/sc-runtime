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
    let db = Ephemeral::create().await.expect("ephemeral database");
    let url = db.url.clone();
    let store = open(&OpenConfig::postgres(url.clone()))
        .await
        .expect("open migrated postgres store");
    let json = tbls::tbls_json("postgres", &url);
    let disagreements = tbls::disagreements(&json, "postgres");
    drop(store);
    db.close().await;
    assert!(disagreements.is_empty(), "{disagreements:?}");
    tbls::schema_bless("postgres", &json);
}
