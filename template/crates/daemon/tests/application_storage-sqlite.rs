use api_types::{CreateWidget, GetWidget, WidgetName};

#[tokio::test]
async fn empty_application_database_is_initialized_and_round_trips_a_widget() {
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
    let deleted = service::delete_widget(
        stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect("delete widget through daemon service");
    assert_eq!(deleted.id, created.id.as_str());
}
