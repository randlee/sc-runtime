//! Real SQLite create-only registration and existing-file compatibility.
#![cfg(feature = "async")]
use sc_runtime_db_sqlite::{SqliteOpenOptions, async_impl::SqliteDatabase};
use sc_storage::{SchemaDriver, SchemaSpec, StorageEngine, StorageErrorKind, register_schema};
const GUARD: std::time::Duration = std::time::Duration::from_secs(1800);
fn spec(owner: &str, table: &str) -> SchemaSpec {
    SchemaSpec::new(owner, "1").add_create_statement(
        StorageEngine::Sqlite,
        format!("CREATE TABLE IF NOT EXISTS {table}(id INTEGER PRIMARY KEY)"),
    )
}
fn options() -> SqliteOpenOptions {
    SqliteOpenOptions {
        write_deadline: GUARD,
        read_deadline: GUARD,
        ..Default::default()
    }
}

#[tokio::test]
async fn creates_owners_concurrently_and_refuses_a_different_version() {
    tokio::time::timeout(GUARD, async {
        let directory = tempfile::tempdir().unwrap();
        let db = SqliteDatabase::open(directory.path().join("schema.db"), options())
            .await
            .unwrap();
        assert_eq!(db.stored_version("a").await.unwrap(), None);
        let create = spec("a", "a");
        let (first, second) =
            tokio::join!(register_schema(&db, &create), register_schema(&db, &create));
        first.unwrap();
        second.unwrap();
        let native = rusqlite::Connection::open(directory.path().join("schema.db")).unwrap();
        let columns = native
            .prepare("PRAGMA table_info(schema_versions)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(columns, ["owner", "schema_version"]);
        register_schema(&db, &spec("b", "b")).await.unwrap();
        assert_eq!(db.stored_version("a").await.unwrap().as_deref(), Some("1"));
        assert_eq!(db.stored_version("b").await.unwrap().as_deref(), Some("1"));
        let error = register_schema(&db, &SchemaSpec::new("a", "2"))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
        assert_eq!(db.stored_version("a").await.unwrap().as_deref(), Some("1"));
    })
    .await
    .expect("schema registration hang guard");
}
#[tokio::test]
async fn existing_application_rows_survive_create_only_registration() {
    tokio::time::timeout(GUARD, async {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("existing.db");
        let native = rusqlite::Connection::open(&path).unwrap();
        native
            .execute_batch(
                "CREATE TABLE existing(id INTEGER PRIMARY KEY); INSERT INTO existing VALUES(7)",
            )
            .unwrap();
        let db = SqliteDatabase::open(&path, options()).await.unwrap();
        register_schema(&db, &spec("existing-owner", "existing"))
            .await
            .unwrap();
        assert_eq!(
            native
                .query_row("SELECT id FROM existing", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            7
        );
        assert_eq!(
            db.stored_version("existing-owner")
                .await
                .unwrap()
                .as_deref(),
            Some("1")
        );
    })
    .await
    .expect("existing schema hang guard");
}
#[tokio::test]
async fn failed_create_rolls_back_statements_and_owner_version() {
    tokio::time::timeout(GUARD, async {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("failed.db");
        let db = SqliteDatabase::open(&path, options()).await.unwrap();
        let failed = spec("failed", "tentative").add_create_statement(StorageEngine::Sqlite, "THIS IS NOT SQL");
        assert!(register_schema(&db, &failed).await.is_err());
        assert_eq!(db.stored_version("failed").await.unwrap(), None);
        let native = rusqlite::Connection::open(path).unwrap();
        assert_eq!(native.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('tentative', 'schema_versions')", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        register_schema(&db, &spec("failed", "tentative")).await.unwrap();
    }).await.expect("failed schema hang guard");
}
