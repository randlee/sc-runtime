use api_types::{CreateWidget, GetWidget, WidgetName};

#[tokio::test]
async fn delete_row_removes_widget_and_reports_missing() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"))
        .await
        .expect("open empty SQLite database");
    round_trip(&stores).await;
}

async fn round_trip(stores: &service::Stores) {
    let created = service::create_widget(
        stores,
        CreateWidget {
            name: WidgetName::parse("round-trip").expect("widget name"),
        },
    )
    .await
    .expect("write widget through daemon service");
    let loaded = service::get_widget(
        stores,
        GetWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect("read widget through daemon service");
    assert_eq!(loaded, created);
    let deleted = service::delete_row(stores, "widgets", created.id.as_str())
        .await
        .expect("delete widget row through daemon service");
    assert_eq!(deleted.id, created.id.as_str());
    let second_delete = service::delete_row(stores, "widgets", created.id.as_str())
        .await
        .expect_err("a second delete must report the absent row");
    assert_eq!(second_delete.code.as_str(), "ROW.NOT_FOUND");
    let get_after_delete = service::get_widget(
        stores,
        GetWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("a deleted widget must not be readable");
    assert_eq!(get_after_delete.code.as_str(), "WIDGET.NOT_FOUND");
    let delete_missing = service::delete_row(stores, "widgets", created.id.as_str())
        .await
        .expect_err("deleting a missing row must be rejected");
    assert_eq!(delete_missing.code.as_str(), "ROW.NOT_FOUND");
}
