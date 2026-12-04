use api_types::{CreateWidget, GetWidget, WidgetName};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

#[tokio::test]
#[ignore = "requires POSTGRES_DATABASE_URL and a real server"]
async fn empty_application_database_is_initialized_and_round_trips_a_widget() {
    let url = std::env::var("POSTGRES_DATABASE_URL").expect("POSTGRES_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let stores = service::Stores::open(directory.path().join("app.db"), url)
        .await
        .expect("open empty SQLite and Postgres databases");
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
#[ignore = "requires POSTGRES_DATABASE_URL and a real server"]
async fn paired_delete_retries_after_sqlite_failure_without_requiring_remote_row() {
    let url = std::env::var("POSTGRES_DATABASE_URL").expect("POSTGRES_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let sqlite_path = directory.path().join("app.db");
    let stores = service::Stores::open(sqlite_path.clone(), url.clone())
        .await
        .expect("open empty SQLite and Postgres databases");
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
    .expect_err("SQLite delete trigger must fail after Postgres delete");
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
    .expect("retry must delete SQLite even though Postgres no longer has the row");
    assert_eq!(retry.id, created.id.as_str());
    let missing = service::get_widget(&stores, GetWidget { id: created.id })
        .await
        .expect_err("successful retry removes the SQLite row");
    assert_eq!(missing.code.as_str(), "WIDGET.NOT_FOUND");
    drop(sqlite);
    drop(stores);
    let mut postgres = sqlx::PgConnection::connect(&url)
        .await
        .expect("connect to Postgres store");
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM widgets WHERE id = $1")
        .bind(retry.id)
        .fetch_one(&mut postgres)
        .await
        .expect("check remote row");
    assert_eq!(count, 0, "the first attempt removed the remote row");
}

#[tokio::test]
#[ignore = "requires POSTGRES_DATABASE_URL and a real server"]
async fn paired_delete_does_not_poll_sqlite_after_remote_failure() {
    let url = std::env::var("POSTGRES_DATABASE_URL").expect("POSTGRES_DATABASE_URL is required");
    let directory = tempfile::tempdir().expect("temporary directory");
    let sqlite_path = directory.path().join("app.db");
    let stores = service::Stores::open(sqlite_path.clone(), url.clone())
        .await
        .expect("open empty SQLite and Postgres databases");
    let created = service::create_widget(
        &stores,
        CreateWidget {
            name: WidgetName::parse("remote-failure-preserves-local").expect("widget name"),
        },
    )
    .await
    .expect("create widget in both stores");
    let mut postgres = sqlx::PgConnection::connect(&url)
        .await
        .expect("connect to Postgres store");
    sqlx::query("CREATE OR REPLACE FUNCTION reject_widget_delete() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'controlled delete failure'; END; $$")
        .execute(&mut postgres)
        .await
        .expect("install controlled Postgres delete failure");
    sqlx::query("CREATE TRIGGER reject_widget_delete BEFORE DELETE ON widgets FOR EACH ROW EXECUTE FUNCTION reject_widget_delete()")
        .execute(&mut postgres)
        .await
        .expect("attach controlled Postgres delete failure");
    let failed = service::delete_widget(
        &stores,
        api_types::DeleteWidget {
            id: created.id.clone(),
        },
    )
    .await
    .expect_err("Postgres delete trigger must fail");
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
    sqlx::query("DROP TRIGGER reject_widget_delete ON widgets")
        .execute(&mut postgres)
        .await
        .expect("remove controlled Postgres trigger");
    sqlx::query("DROP FUNCTION reject_widget_delete()")
        .execute(&mut postgres)
        .await
        .expect("remove controlled Postgres function");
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
