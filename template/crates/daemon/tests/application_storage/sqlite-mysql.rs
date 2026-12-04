use api_types::{CreateWidget, GetWidget, WidgetName};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

#[tokio::test]
#[ignore = "requires MYSQL_DATABASE_URL and a real server"]
async fn empty_application_database_is_initialized_and_round_trips_a_widget() {
    let url = std::env::var("MYSQL_DATABASE_URL").expect("MYSQL_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"), url)
        .await
        .expect("open empty SQLite and MySQL databases");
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

#[tokio::test]
#[ignore = "requires MYSQL_DATABASE_URL and a real server"]
async fn paired_delete_retries_after_sqlite_failure_without_requiring_remote_row() {
    let url = std::env::var("MYSQL_DATABASE_URL").expect("MYSQL_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let sqlite_path = directory.path().join("app.db");
    let stores = service::Stores::open(sqlite_path.clone(), url.clone())
        .await
        .expect("open empty SQLite and MySQL databases");
    let created = service::create_widget(
        &stores,
        CreateWidget {
            name: WidgetName::parse("retry-after-local-failure").expect("widget name"),
        },
    )
    .await
    .expect("create widget in both stores");
    let mut sqlite =
        SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&sqlite_path))
            .await
            .expect("connect to SQLite application store");
    sqlx::query("CREATE TRIGGER reject_widget_delete BEFORE DELETE ON widgets BEGIN SELECT RAISE(ABORT, 'controlled delete failure'); END")
        .execute(&mut sqlite)
        .await
        .expect("install controlled SQLite delete failure");
    let first_delete = service::delete_widget(
        &stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("SQLite delete trigger must fail after MySQL delete");
    assert_eq!(first_delete.code.as_str(), "DBSQ.SQLITE");
    sqlx::query("DROP TRIGGER reject_widget_delete")
        .execute(&mut sqlite)
        .await
        .expect("remove controlled SQLite delete failure");
    let retry = service::delete_widget(
        &stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect("retry must delete SQLite even though MySQL no longer has the row");
    assert_eq!(retry.id, created.id.as_str());
    let missing = service::get_widget(&stores, GetWidget { id: created.id })
        .await
        .expect_err("successful retry removes the SQLite row");
    assert_eq!(missing.code.as_str(), "WIDGET.NOT_FOUND");
    drop(sqlite);
    drop(stores);
    let mut mysql = sqlx::MySqlConnection::connect(&url)
        .await
        .expect("connect to MySQL store");
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM widgets WHERE id = ?")
        .bind(retry.id)
        .fetch_one(&mut mysql)
        .await
        .expect("check remote row");
    assert_eq!(count, 0, "the first attempt removed the remote row");
}

#[tokio::test]
#[ignore = "requires MYSQL_DATABASE_URL and a real server"]
async fn paired_delete_does_not_poll_sqlite_after_remote_failure() {
    let url = std::env::var("MYSQL_DATABASE_URL").expect("MYSQL_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let sqlite_path = directory.path().join("app.db");
    let stores = service::Stores::open(sqlite_path, url.clone())
        .await
        .expect("open empty SQLite and MySQL databases");
    let created = service::create_widget(
        &stores,
        CreateWidget {
            name: WidgetName::parse("remote-failure-preserves-local").expect("widget name"),
        },
    )
    .await
    .expect("create widget in both stores");
    let mut mysql = sqlx::MySqlConnection::connect(&url)
        .await
        .expect("connect to MySQL store");
    sqlx::query("CREATE TRIGGER reject_widget_delete BEFORE DELETE ON widgets FOR EACH ROW SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'controlled delete failure'")
        .execute(&mut mysql)
        .await
        .expect("install controlled MySQL delete failure");
    let failed = service::delete_widget(
        &stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("MySQL delete trigger must fail");
    assert_eq!(failed.code.as_str(), "DBSX.DATABASE");
    let still_present = service::get_widget(
        &stores,
        GetWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect("remote failure must leave SQLite untouched");
    assert_eq!(still_present.id, created.id);
    sqlx::query("DROP TRIGGER reject_widget_delete")
        .execute(&mut mysql)
        .await
        .expect("remove controlled MySQL trigger");
    let deleted = service::delete_widget(
        &stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect("delete succeeds after removing trigger");
    assert_eq!(deleted.id, created.id.as_str());
}
