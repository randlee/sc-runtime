use sc_cron::*;
use serde_json::json;
use std::{path::Path, sync::Arc, time::Duration};
struct Observer;
impl sc_runtime_db_sqlite::SqliteObservability for Observer {
    fn emit(
        &self,
        _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
    ) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}
fn open(path: &Path) -> CronStorage {
    let adapter = sc_runtime_db_sqlite::SharedDb::new(
        path,
        Arc::new(Observer),
        sc_runtime_db_sqlite::SharedReadPoolConfig::default(),
    )
    .unwrap();
    CronStorage::new(adapter, ScheduleLimits::default())
}
fn spec(name: &str, hook: HookTarget, environment: HookEnvironment) -> ScheduleSpec {
    ScheduleSpec::with_hook(name, "* * * * *", Duration::from_secs(10), json!({}), hook)
        .unwrap()
        .with_environment(environment)
        .unwrap()
}
#[tokio::test]
async fn first_release_schema_roundtrip_empty_default_corruption_and_non_destructive_rejection() {
    let root = tempfile::tempdir().expect("root");
    let path = root.path().join("cron.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(connection);
    let store = open(&path);
    let now: Timestamp = "2026-10-01T00:00:00Z".parse().expect("time");
    let environment = HookEnvironment::new()
        .set("PERSISTED", "deliberate-plaintext")
        .expect("set");
    let row = store
        .create(
            &NewSchedule {
                spec: spec(
                    "stored",
                    HookTarget::python("module.py").expect("hook"),
                    environment.clone(),
                ),
                jitter: Duration::ZERO,
                next_run_at: now,
            },
            now,
        )
        .await
        .expect("create");
    assert_eq!(
        store
            .get(row.id)
            .await
            .expect("get")
            .expect("row")
            .spec
            .environment,
        environment
    );
    let connection = rusqlite::Connection::open(&path).expect("connection");
    assert_eq!(SCHEMA_VERSION, 1);
    let encoded: String = connection
        .query_row("SELECT hook_environment FROM sc_cron_schedule", [], |r| {
            r.get(0)
        })
        .expect("document");
    assert!(encoded.contains("deliberate-plaintext"));
    let default:String=connection.query_row("SELECT dflt_value FROM pragma_table_info('sc_cron_schedule') WHERE name='hook_environment'",[],|r|r.get(0)).expect("default");
    assert_eq!(default, "'{\"dotenv\":[],\"variables\":{}}'");
    connection.execute("UPDATE sc_cron_schedule SET hook_environment = '{\"dotenv\":[],\"variables\":{\"A\":{\"clear\":false}}}'",[]).expect("corrupt");
    assert!(store.list_active().await.expect("bounded skip").is_empty());
    drop(store);
    drop(connection);
    assert!(open(&path).list_active().await.is_ok());
    let incompatible = root.path().join("incompatible.db");
    let connection = rusqlite::Connection::open(&incompatible).expect("connection");
    connection.execute_batch("CREATE TABLE sc_cron_schedule(id INTEGER PRIMARY KEY, value TEXT); INSERT INTO sc_cron_schedule VALUES(1,'preserve'); PRAGMA user_version=1;").expect("incompatible");
    let error = open(&incompatible).list_active().await.expect_err("reject");
    assert!(error.recovery().contains("recreate"));
    let kept: String = connection
        .query_row("SELECT value FROM sc_cron_schedule", [], |r| r.get(0))
        .expect("untouched");
    assert_eq!(kept, "preserve");
}
