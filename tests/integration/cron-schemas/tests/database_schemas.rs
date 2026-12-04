//! Engine DDL is executed by a real application connection, then used by CronStorage.
use sc_cron::{CronRow, CronStorage, NewSchedule, ScheduleLimits, ScheduleSpec, Timestamp};
use sc_runtime_db_sqlx::{MySqlDatabase, MySqlOpenOptions, PostgresDatabase, PostgresOpenOptions};
use sc_storage::{AtomicStorage, Storage};
use sqlx::{Connection, Executor, MySqlConnection, PgConnection, Row};
use std::{sync::Arc, time::Duration};

const GUARD: Duration = Duration::from_secs(60);

async fn bounded<F: std::future::Future>(future: F) -> F::Output {
    tokio::time::timeout(GUARD, future)
        .await
        .expect("database operation exceeded guard")
}

fn sqlite_columns() -> Vec<(String, bool)> {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    let mut statement = connection
        .prepare("PRAGMA table_info(sc_cron_schedule)")
        .unwrap();
    statement
        .query_map([], |row| {
            let name: String = row.get(1)?;
            let not_null: bool = row.get(3)?;
            let primary: bool = row.get(5)?;
            Ok((name, not_null || primary))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

async fn roundtrip<A>(adapter: A)
where
    A: Storage<CronRow> + AtomicStorage + Send + Sync + 'static,
{
    let store = CronStorage::new(adapter, ScheduleLimits::default());
    let at: Timestamp = "2026-10-19T00:00:00Z".parse().unwrap();
    let spec = ScheduleSpec::new(
        "name",
        "0 * * * * *",
        Duration::from_secs(20),
        serde_json::json!({"source":"live"}),
    )
    .unwrap();
    let row = store
        .create(
            &NewSchedule {
                spec,
                jitter: Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    let second = store
        .create(
            &NewSchedule {
                spec: ScheduleSpec::new(
                    "NAME",
                    "0 * * * * *",
                    Duration::from_secs(20),
                    serde_json::json!({}),
                )
                .unwrap(),
                jitter: Duration::ZERO,
                next_run_at: at,
            },
            at,
        )
        .await
        .unwrap();
    assert_ne!(row.id, second.id, "name uniqueness is case-sensitive");
    assert_eq!(store.list_active().await.unwrap().len(), 2);
    assert!(
        store
            .stop(row.id, row.generation, at, "stopped")
            .await
            .unwrap()
    );
    let saved = store.get(row.id).await.unwrap().unwrap();
    assert_eq!(saved.stop_reason.as_deref(), Some("stopped"));
    assert!(saved.ended_at.is_some());
    assert_eq!(store.list_active().await.unwrap().len(), 1);
}

async fn assert_missing_table<A>(adapter: A)
where
    A: Storage<CronRow> + AtomicStorage + Send + Sync + 'static,
{
    let store = CronStorage::new(adapter, ScheduleLimits::default());
    let error = store.list_active().await.unwrap_err();
    let sc_cron::CronError::Store(error) = error else {
        panic!("expected store error")
    };
    assert_eq!(error.kind(), sc_cron::StoreErrorKind::SchemaMismatch);
}

#[test]
fn sqlite_schema_is_the_exact_released_text() {
    assert_eq!(
        sc_cron::SQLITE_SCHEMA,
        include_str!("../../cron-consumer/tests/cron-v1-schema.sql")
    );
    assert_eq!(sqlite_columns().len(), 18);
}

struct Observer;
impl sc_runtime_db_sqlite::SqliteObservability for Observer {
    fn emit(
        &self,
        _: sc_runtime_db_sqlite::SqliteObservabilityEvent,
    ) -> Result<(), sc_storage::StorageError> {
        Ok(())
    }
}

#[tokio::test]
async fn sqlite_schema_runs_through_the_adapter() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("cron.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    drop(connection);
    let adapter = sc_runtime_db_sqlite::SharedDb::new(
        &path,
        Arc::new(Observer),
        sc_runtime_db_sqlite::SharedReadPoolConfig::default(),
    )
    .unwrap();
    roundtrip(adapter).await;
}

#[test]
fn sqlite_schema_second_execution_refuses_without_changing_rows() {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    connection.execute_batch(sc_cron::SQLITE_SCHEMA).unwrap();
    connection.execute("INSERT INTO sc_cron_schedule (id,generation,name,expr,timeout_ms,jitter_ms,payload,created_at,next_run_at) VALUES (1,1,'kept','0 * * * * *',1000,0,'{}','2026-10-19T00:00:00Z','2026-10-19T00:01:00Z')", []).unwrap();
    assert!(connection.execute_batch(sc_cron::SQLITE_SCHEMA).is_err());
    let row: (i64, String) = connection
        .query_row("SELECT id,name FROM sc_cron_schedule", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!(row, (1, "kept".into()));
}

#[tokio::test]
async fn sqlite_store_does_not_create_a_missing_table() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("empty.db");
    let adapter = sc_runtime_db_sqlite::SharedDb::new(
        &path,
        Arc::new(Observer),
        sc_runtime_db_sqlite::SharedReadPoolConfig::default(),
    )
    .unwrap();
    let store = CronStorage::new(adapter, ScheduleLimits::default());
    let error = store.list_active().await.unwrap_err();
    assert!(
        matches!(error, sc_cron::CronError::Store(ref error) if error.kind() == sc_cron::StoreErrorKind::SchemaMismatch)
    );
    let connection = rusqlite::Connection::open(&path).unwrap();
    let count: i64 = connection
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='sc_cron_schedule'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0, "sc-cron did not create a schedule table");
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn postgres_schema_has_the_v1_shape_and_runs_through_the_adapter() {
    let url = std::env::var("SC_SQLX_POSTGRES_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("sc_cron_schema_pg_{}", std::process::id());
    let mut admin = bounded(PgConnection::connect(&url)).await.unwrap();
    bounded(admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{name}\""
    )))))
    .await
    .unwrap();
    let isolated = format!("{prefix}/{name}");
    let mut test = tokio::spawn(async move {
        let mut connection = PgConnection::connect(&isolated).await.unwrap();
        assert_missing_table(
            PostgresDatabase::open(&isolated, PostgresOpenOptions::default())
                .await
                .unwrap(),
        )
        .await;
        let absent: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'sc_cron_schedule'").fetch_one(&mut connection).await.unwrap();
        assert_eq!(absent, 0);
        connection.execute(sc_cron::POSTGRES_SCHEMA).await.unwrap();
        connection.execute(sc_cron::POSTGRES_SCHEMA).await.unwrap();
        let columns = sqlx::query("SELECT column_name, is_nullable FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'sc_cron_schedule' ORDER BY ordinal_position").fetch_all(&mut connection).await.unwrap();
        let columns: Vec<_> = columns
            .into_iter()
            .map(|r| (r.get::<String, _>(0), r.get::<String, _>(1) == "NO"))
            .collect();
        assert_eq!(columns, sqlite_columns());
        let keys = sqlx::query("SELECT k.column_name FROM information_schema.table_constraints t JOIN information_schema.key_column_usage k USING (constraint_catalog, constraint_schema, constraint_name) WHERE t.table_schema = 'public' AND t.table_name = 'sc_cron_schedule' AND t.constraint_type = 'PRIMARY KEY' ORDER BY k.ordinal_position").fetch_all(&mut connection).await.unwrap();
        assert_eq!(
            keys.iter()
                .map(|r| r.get::<String, _>(0))
                .collect::<Vec<_>>(),
            ["id"]
        );
        connection.close().await.unwrap();
        roundtrip(
            PostgresDatabase::open(&isolated, PostgresOpenOptions::default())
                .await
                .unwrap(),
        )
        .await;
    });
    let outcome = tokio::time::timeout(GUARD, &mut test).await;
    if outcome.is_err() {
        test.abort();
        let _ = test.await;
    }
    bounded(admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE \"{name}\" WITH (FORCE)"
    )))))
    .await
    .unwrap();
    outcome.expect("PostgreSQL proof exceeded guard").unwrap();
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn mysql_schema_has_the_v1_shape_and_runs_through_the_adapter() {
    let url = std::env::var("SC_SQLX_MYSQL_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let name = format!("sc_cron_schema_my_{}", std::process::id());
    let mut admin = bounded(MySqlConnection::connect(&url)).await.unwrap();
    bounded(admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE `{name}`"
    )))))
    .await
    .unwrap();
    let isolated = format!("{prefix}/{name}");
    let mut test = tokio::spawn(async move {
        let mut connection = MySqlConnection::connect(&isolated).await.unwrap();
        assert_missing_table(
            MySqlDatabase::open(&isolated, MySqlOpenOptions::default())
                .await
                .unwrap(),
        )
        .await;
        let absent: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'sc_cron_schedule'").fetch_one(&mut connection).await.unwrap();
        assert_eq!(absent, 0);
        connection.execute(sc_cron::MYSQL_SCHEMA).await.unwrap();
        connection.execute(sc_cron::MYSQL_SCHEMA).await.unwrap();
        let columns = sqlx::query("SELECT column_name, is_nullable FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'sc_cron_schedule' ORDER BY ordinal_position").fetch_all(&mut connection).await.unwrap();
        let columns: Vec<_> = columns
            .into_iter()
            .map(|r| (r.get::<String, _>(0), r.get::<String, _>(1) == "NO"))
            .collect();
        assert_eq!(columns, sqlite_columns());
        let keys = sqlx::query("SELECT column_name FROM information_schema.key_column_usage WHERE table_schema = DATABASE() AND table_name = 'sc_cron_schedule' AND constraint_name = 'PRIMARY' ORDER BY ordinal_position").fetch_all(&mut connection).await.unwrap();
        assert_eq!(
            keys.iter()
                .map(|r| r.get::<String, _>(0))
                .collect::<Vec<_>>(),
            ["id"]
        );
        connection.close().await.unwrap();
        roundtrip(
            MySqlDatabase::open(&isolated, MySqlOpenOptions::default())
                .await
                .unwrap(),
        )
        .await;
    });
    let outcome = tokio::time::timeout(GUARD, &mut test).await;
    if outcome.is_err() {
        test.abort();
        let _ = test.await;
    }
    bounded(admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE `{name}`"
    )))))
    .await
    .unwrap();
    outcome.expect("MySQL proof exceeded guard").unwrap();
}
