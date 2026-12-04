use api_types::{CreateWidget, GetWidget, WidgetName};

#[tokio::test]
async fn empty_application_database_is_initialized_and_round_trips_a_widget() {
    {% if db == "sqlite" %}
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"))
        .await
        .expect("open empty SQLite database");
    {% elsif db == "postgres" %}
    let variable = "POSTGRES_DATABASE_URL";
    let Ok(url) = std::env::var(variable) else {
        assert_ne!(std::env::var("REQUIRE_SERVER_DATABASE").as_deref(), Ok("1"), "{variable} is required");
        return;
    };
    let stores = service::Stores::open(url).await.expect("open empty Postgres database");
    {% elsif db == "mysql" %}
    let variable = "MYSQL_DATABASE_URL";
    let Ok(url) = std::env::var(variable) else {
        assert_ne!(std::env::var("REQUIRE_SERVER_DATABASE").as_deref(), Ok("1"), "{variable} is required");
        return;
    };
    let stores = service::Stores::open(url).await.expect("open empty MySQL database");
    {% elsif db == "sqlite-postgres" %}
    let variable = "POSTGRES_DATABASE_URL";
    let Ok(url) = std::env::var(variable) else {
        assert_ne!(std::env::var("REQUIRE_SERVER_DATABASE").as_deref(), Ok("1"), "{variable} is required");
        return;
    };
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"), url)
        .await
        .expect("open empty SQLite and Postgres databases");
    {% elsif db == "sqlite-mysql" %}
    let variable = "MYSQL_DATABASE_URL";
    let Ok(url) = std::env::var(variable) else {
        assert_ne!(std::env::var("REQUIRE_SERVER_DATABASE").as_deref(), Ok("1"), "{variable} is required");
        return;
    };
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"), url)
        .await
        .expect("open empty SQLite and MySQL databases");
    {% endif %}
    let created = service::create_widget(
        &stores,
        CreateWidget { name: WidgetName::parse("round-trip").expect("widget name") },
    )
    .await
    .expect("write widget through daemon service");
    let loaded = service::get_widget(&stores, GetWidget { id: created.id.clone() })
        .await
        .expect("read widget through daemon service");
    assert_eq!(loaded, created);
}
