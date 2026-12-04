use api_types::{CreateWidget, GetWidget, WidgetName};

#[tokio::test]
#[ignore = "requires POSTGRES_DATABASE_URL and a real server"]
async fn empty_application_database_is_initialized_and_round_trips_a_widget() {
    let url = std::env::var("POSTGRES_DATABASE_URL").expect("POSTGRES_DATABASE_URL is required");
    let stores = service::Stores::open(url)
        .await
        .expect("open empty Postgres database");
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
    let get_after_delete = service::get_widget(
        stores,
        GetWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("a deleted widget must not be readable");
    assert_eq!(get_after_delete.code.as_str(), "WIDGET.NOT_FOUND");
    let delete_missing = service::delete_widget(
        stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("deleting a missing row must be rejected");
    assert_eq!(delete_missing.code.as_str(), "ROW.NOT_FOUND");
}
