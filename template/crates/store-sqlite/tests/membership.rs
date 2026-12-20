use schema::{EngineMembership, Membership};
use std::collections::BTreeMap;

#[path = "../../schema/tests/support/tbls.rs"]
mod tbls;

#[tokio::test]
async fn membership_matches_migrated_schema() {
    let root = tempfile::tempdir().expect("temporary SQLite directory");
    let path = root.path().join("widgets.db");
    let store = store_sqlite::open(&store_sqlite::OpenConfig::sqlite(&path))
        .await
        .expect("open migrated SQLite store");
    tbls::assert_membership(&format!("sqlite://{}", path.display()), "sqlite");
    drop(store);
}

#[test]
fn disagreements_reports_planted_mismatch() {
    let actual = ["widgets", "widgets.id", "widgets.name"]
        .map(String::from)
        .into_iter()
        .collect();
    let correct = tbls::configured_membership();
    assert!(tbls::disagreements(&correct, "sqlite", &actual).is_empty());
    let incorrect =
        Membership::try_new(vec!["missing".into()], BTreeMap::new()).expect("membership");
    assert_eq!(
        tbls::disagreements(&incorrect, "sqlite", &actual),
        [
            "unexpected: widgets",
            "unexpected: widgets.id",
            "unexpected: widgets.name",
            "missing: missing"
        ]
    );
}

#[test]
fn disagreements_rejects_columns_declared_only_on_another_engine() {
    let actual = ["widgets", "widgets.id", "widgets.host_id"]
        .map(String::from)
        .into_iter()
        .collect();
    let membership = Membership::try_new(
        vec!["widgets".into()],
        BTreeMap::from([(
            "sqlite".into(),
            EngineMembership::new(vec![], vec!["widgets.host_id".into()]),
        )]),
    )
    .expect("membership");
    assert!(tbls::disagreements(&membership, "sqlite", &actual).is_empty());
    assert_eq!(
        tbls::disagreements(&membership, "postgres", &actual),
        ["unexpected: widgets.host_id"]
    );
}
