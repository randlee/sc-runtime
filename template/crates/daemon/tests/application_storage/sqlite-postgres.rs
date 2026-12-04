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
    let deleted = service::delete_row(stores, "widgets", created.id.as_str())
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
    sqlx::raw_sql("DROP TRIGGER IF EXISTS reject_widget_delete")
        .execute(&mut sqlite)
        .await
        .expect("remove stale controlled SQLite trigger");
    sqlx::raw_sql("CREATE TRIGGER reject_widget_delete BEFORE DELETE ON widgets BEGIN SELECT RAISE(ABORT, 'controlled delete failure'); END")
        .execute(&mut sqlite)
        .await
        .expect("install controlled SQLite delete failure");
    let first_delete = service::delete_row(&stores, "widgets", created.id.as_str()).await;
    let trigger_cleanup = sqlx::raw_sql("DROP TRIGGER IF EXISTS reject_widget_delete")
        .execute(&mut sqlite)
        .await;
    trigger_cleanup.expect("remove controlled SQLite delete failure before assertions");
    let first_delete =
        first_delete.expect_err("SQLite delete trigger must fail after Postgres delete");
    assert_eq!(first_delete.code.as_str(), "DBSQ.SQLITE");

    let retry = service::delete_row(&stores, "widgets", created.id.as_str())
        .await
        .expect("retry must delete SQLite even though Postgres no longer has the row");
    assert_eq!(retry.id, created.id.as_str());
    let missing = service::get_widget(&stores, GetWidget { id: created.id })
        .await
        .expect_err("successful retry removes the SQLite row");
    assert_eq!(missing.code.as_str(), "WIDGET.NOT_FOUND");
    let third_delete = service::delete_row(&stores, "widgets", retry.id.as_str())
        .await
        .expect_err("third delete must report the row is missing");
    assert_eq!(third_delete.code.as_str(), "ROW.NOT_FOUND");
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
    let mut sqlite =
        SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&sqlite_path))
            .await
            .expect("connect to SQLite application store");
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS delete_audit (widget_id TEXT NOT NULL)")
        .execute(&mut sqlite)
        .await
        .expect("create SQLite delete audit table");
    sqlx::raw_sql("DELETE FROM delete_audit")
        .execute(&mut sqlite)
        .await
        .expect("clear SQLite delete audit table");
    sqlx::raw_sql("DROP TRIGGER IF EXISTS audit_widget_delete")
        .execute(&mut sqlite)
        .await
        .expect("remove stale SQLite audit trigger");
    sqlx::raw_sql("CREATE TRIGGER audit_widget_delete BEFORE DELETE ON widgets BEGIN INSERT INTO delete_audit(widget_id) VALUES (OLD.id); END")
        .execute(&mut sqlite)
        .await
        .expect("install controlled SQLite audit trigger");
    sqlx::raw_sql("DROP TRIGGER IF EXISTS reject_widget_delete ON widgets")
        .execute(&mut postgres)
        .await
        .expect("remove stale controlled Postgres trigger");
    sqlx::raw_sql("DROP FUNCTION IF EXISTS reject_widget_delete()")
        .execute(&mut postgres)
        .await
        .expect("remove stale controlled Postgres function");
    sqlx::raw_sql("CREATE OR REPLACE FUNCTION reject_widget_delete() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'controlled delete failure'; END; $$; CREATE TRIGGER reject_widget_delete BEFORE DELETE ON widgets FOR EACH ROW EXECUTE FUNCTION reject_widget_delete();")
        .execute(&mut postgres)
        .await
        .expect("install controlled Postgres delete failure");
    let failed = service::delete_row(&stores, "widgets", created.id.as_str()).await;
    let still_present = service::get_widget(
        &stores,
        GetWidget {
            id: created.id.clone(),
        },
    )
    .await;
    let audit_count = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM delete_audit")
        .fetch_one(&mut sqlite)
        .await;
    let trigger_cleanup = sqlx::raw_sql("DROP TRIGGER IF EXISTS reject_widget_delete ON widgets; DROP FUNCTION IF EXISTS reject_widget_delete();")
        .execute(&mut postgres)
        .await;
    let audit_cleanup = sqlx::raw_sql("DROP TRIGGER IF EXISTS audit_widget_delete")
        .execute(&mut sqlite)
        .await;
    trigger_cleanup.expect("remove controlled Postgres trigger before assertions");
    audit_cleanup.expect("remove controlled SQLite audit trigger before assertions");
    let failed = failed.expect_err("Postgres delete trigger must fail");
    assert_eq!(failed.code.as_str(), "DBSX.DATABASE");
    assert_eq!(
        still_present.expect("remote failure preserves SQLite").id,
        created.id
    );
    assert_eq!(audit_count.expect("read SQLite delete audit"), 0);
    let deleted = service::delete_row(&stores, "widgets", created.id.as_str())
        .await
        .expect("delete succeeds after removing trigger");
    assert_eq!(deleted.id, created.id.as_str());
}
