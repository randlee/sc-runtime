//! Real composition checks for the consumer-owned first-release database.
use sc_cron::{CronStorage, NewSchedule, ScheduleLimits, ScheduleSpec, Timestamp};
use sc_runtime_db_sqlite::{
    SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
};
use std::{path::Path, sync::Arc, time::Duration};

struct Observer;
impl SqliteObservability for Observer {
    fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
fn open(path: &Path) -> CronStorage {
    let adapter = SharedDb::new(path, Arc::new(Observer), SharedReadPoolConfig::default()).unwrap();
    CronStorage::new(adapter, ScheduleLimits::default())
}
fn row(name: &str, now: Timestamp) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "* * * * *",
            Duration::from_secs(1),
            serde_json::json!({}),
        )
        .unwrap(),
        jitter: Duration::ZERO,
        next_run_at: now,
    }
}
#[tokio::test]
async fn an_existing_v1_file_retains_both_schedules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cron.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    let v1_schema = include_str!("cron-v1-schema.sql");
    assert_eq!(sc_cron::SQLITE_SCHEMA, v1_schema);
    conn.execute_batch(v1_schema).unwrap();
    conn.execute_batch("PRAGMA user_version=1; INSERT INTO sc_cron_schedule (id,generation,name,expr,timeout_ms,jitter_ms,payload,created_at,next_run_at) VALUES (1,1,'old-a','* * * * *',1000,0,'{}','2026-10-01T00:00:00Z','2026-10-02T00:00:00Z'),(2,2,'old-b','* * * * *',1000,0,'{}','2026-10-01T00:00:00Z','2026-10-02T00:00:00Z');").unwrap();
    drop(conn);
    let store = open(&path);
    let rows = store.list_active().await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.id.get(), r.spec.name.as_str()))
            .collect::<Vec<_>>(),
        [(1, "old-a"), (2, "old-b")]
    );
    let conn = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM sc_cron_schedule", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
}
#[tokio::test]
async fn a_database_with_other_tables_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE other_table (id INTEGER PRIMARY KEY, value TEXT); INSERT INTO other_table VALUES (1,'keep');").unwrap();
    conn.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(conn);
    let store = open(&path);
    let now: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
    let made = store.create(&row("new", now), now).await.unwrap();
    assert_eq!(store.get(made.id).await.unwrap(), Some(made));
    let conn = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        conn.query_row("SELECT value FROM other_table WHERE id=1", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "keep"
    );
}
#[tokio::test]
async fn user_version_is_neither_read_nor_written() {
    for version in [0, 2] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
        drop(conn);
        let store = open(&path);
        let now: Timestamp = "2026-10-01T00:00:00Z".parse().unwrap();
        let made = store.create(&row("new", now), now).await.unwrap();
        assert_eq!(store.get(made.id).await.unwrap(), Some(made));
        let conn = rusqlite::Connection::open(path).unwrap();
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            version
        );
    }
}
#[tokio::test]
async fn unreadable_schedule_columns_reject_load_without_modification() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("incompatible.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE sc_cron_schedule(id INTEGER PRIMARY KEY, value TEXT); INSERT INTO sc_cron_schedule VALUES(1,'preserve'); PRAGMA user_version=1;").unwrap();
    drop(conn);
    let store = open(&path);
    let error = store.list_active().await.unwrap_err();
    assert!(
        matches!(&error, sc_cron::CronError::Store(e) if e.kind() == sc_cron::StoreErrorKind::SchemaMismatch)
    );
    assert!(error.recovery().contains("recreate"));
    let conn = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        conn.query_row("SELECT value FROM sc_cron_schedule WHERE id=1", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap(),
        "preserve"
    );
}
