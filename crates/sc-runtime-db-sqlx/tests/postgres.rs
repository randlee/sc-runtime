#![cfg(feature = "postgres")]
use sc_runtime_db_sqlx::{PostgresDatabase, PostgresOpenOptions};
use sc_storage::conformance;
use sqlx::{Connection, Executor, PgConnection};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static NEXT: AtomicU64 = AtomicU64::new(0);
const GUARD: Duration = Duration::from_secs(60);
async fn bounded<F: std::future::Future>(future: F, what: &str) -> F::Output {
    tokio::time::timeout(GUARD, future)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}
async fn with_database<F, Fut>(test: F)
where
    F: FnOnce(PostgresDatabase) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    with_database_url(|db, _| test(db)).await;
}
async fn with_database_url<F, Fut>(test: F)
where
    F: FnOnce(PostgresDatabase, String) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let url = std::env::var("SC_SQLX_POSTGRES_URL")
        .expect("SC_SQLX_POSTGRES_URL is required for live PostgreSQL tests");
    let (prefix, _) = url.rsplit_once('/').expect("URL must include a database");
    let name = format!(
        "sc_sqlx_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut admin = bounded(PgConnection::connect(&url), "admin connection")
        .await
        .expect("connect to PostgreSQL");
    bounded(
        admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE \"{name}\""
        )))),
        "database creation",
    )
    .await
    .expect("create isolated database");
    let isolated = format!("{prefix}/{name}");
    let db = bounded(
        PostgresDatabase::open(&isolated, PostgresOpenOptions::default()),
        "isolated pool",
    )
    .await
    .expect("open isolated database");
    let mut conn = bounded(PgConnection::connect(&isolated), "fixture connection")
        .await
        .expect("connect fixture");
    for sql in conformance::POSTGRES_CREATE_STATEMENTS {
        bounded(conn.execute(*sql), "conformance table creation")
            .await
            .expect("create conformance table");
    }
    bounded(conn.execute("CREATE VIEW isolation_view AS SELECT 1::bigint AS id, current_setting('transaction_isolation') AS level"), "isolation view creation").await.expect("create isolation view");
    bounded(conn.close(), "fixture close")
        .await
        .expect("close fixture");
    let mut task = tokio::spawn(test(db, isolated));
    let outcome = tokio::time::timeout(GUARD, &mut task).await;
    if outcome.is_err() {
        task.abort();
        let _ = task.await;
    }
    bounded(
        admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE \"{name}\" WITH (FORCE)"
        )))),
        "database removal",
    )
    .await
    .expect("drop isolated database");
    bounded(admin.close(), "admin close")
        .await
        .expect("close admin connection");
    outcome
        .expect("live PostgreSQL test exceeded guard")
        .expect("live PostgreSQL test failed");
}
macro_rules! cases {
    ($($name:ident),+ $(,)?) => { $(
        #[tokio::test]
        #[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
        async fn $name() { with_database(|db| async move { conformance::$name(&db).await.expect("storage conformance"); }).await; }
    )+ };
}
cases!(
    write_read_replace_read_all,
    two_column_key_write_read_replace_read_all,
    text_with_quote_round_trips,
    read_where_one_condition_descending_limit,
    read_where_two_conditions,
    read_where_each_operator,
    is_null_and_is_not_null,
    text_byte_order,
    null_order_column_place,
    delete_keeps_row_sharing_first_key,
    equal_order_column_ascending_key,
    count_each_filter,
    delete_true_then_false,
    unknown_column_is_refused,
    transaction_read_where_honors_large_limit,
    transaction_commits_two_row_types,
    transaction_rolls_back_producer_error,
    transaction_handle_crud_and_queries,
    read_only_transaction_refuses_mutations,
    transaction_value_error_and_borrowed_producer
);

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn transaction_ignored_statement_error() {
    with_database(|db| async move {
        conformance::transaction_ignored_statement_error(&db, true)
            .await
            .expect("storage conformance");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn serializable_transactions_retry_with_a_fresh_producer() {
    with_database(|db| async move {
        let gate = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        conformance::server_transactions_retry_with_fresh_producers(&db, move || {
            let gate = std::sync::Arc::clone(&gate);
            async move {
                bounded(gate.wait(), "both counter producers read").await;
            }
        })
        .await
        .expect("fresh retry conformance");
        conformance::conflicts_exhaust_the_retry_bound(&db, 4).await;
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real server"]
async fn serializable_transactions_prevent_write_skew() {
    with_database(|db| async move {
        let gate = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        conformance::server_transactions_prevent_write_skew(&db, move || {
            let gate = std::sync::Arc::clone(&gate);
            async move {
                bounded(gate.wait(), "both A/B producers read").await;
            }
        })
        .await
        .expect("write skew conformance");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real server"]
async fn constraint_failure_is_typed() {
    with_database(|db| async move {
        conformance::constraint_failure_is_typed(&db, "DBSX.CONSTRAINT")
            .await
            .expect("constraint conformance");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn read_write_transaction_uses_serializable_isolation() {
    use sc_storage::{
        AtomicStorage, StorageError, StorageRow, StorageValue, TransactionMode, TransactionSpec,
    };
    struct Isolation(String);
    impl StorageRow for Isolation {
        const TABLE: &'static str = "isolation_view";
        const COLUMNS: &'static [&'static str] = &["id", "level"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(1),
                StorageValue::Text(self.0.clone()),
            ])
        }
        fn decode(v: Vec<StorageValue>) -> Result<Self, StorageError> {
            match v.as_slice() {
                [StorageValue::Integer(1), StorageValue::Text(s)] => Ok(Self(s.clone())),
                _ => Err(StorageError::new(
                    sc_storage::StorageErrorKind::Other,
                    "TEST.DECODE",
                    "bad isolation row",
                    false,
                    "inspect row",
                )),
            }
        }
    }
    // The view is created in this test's isolated database by the fixture.
    with_database(|db| async move {
        let level = db
            .transaction(
                &TransactionSpec::new("isolation", TransactionMode::ReadWrite),
                |tx| {
                    Box::pin(async move {
                        Ok(tx
                            .read::<Isolation>(&[StorageValue::Integer(1)])
                            .await?
                            .expect("isolation row")
                            .0)
                    })
                },
            )
            .await
            .expect("isolation transaction");
        assert_eq!(level, "serializable");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn schema_registration_creates_owners_concurrently_and_refuses_version_mismatch() {
    use sc_storage::{SchemaDriver, SchemaSpec, StorageEngine, register_schema};
    with_database_url(|db, url| async move {
        let engine = StorageEngine::Postgres;
        assert_eq!(db.stored_version("a").await.unwrap(), None);
        let create = SchemaSpec::new("a", "1")
            .add_create_statement(engine, "CREATE TABLE schema_a (id BIGINT PRIMARY KEY)");
        let (first, second) =
            tokio::join!(register_schema(&db, &create), register_schema(&db, &create));
        first.unwrap();
        second.unwrap();
        let mut catalog = PgConnection::connect(&url).await.unwrap();
        let columns: Vec<String> = sqlx::query_scalar("SELECT column_name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = 'schema_versions' ORDER BY ordinal_position")
            .fetch_all(&mut catalog).await.unwrap();
        assert_eq!(columns, ["owner", "schema_version"]);
        catalog.close().await.unwrap();
        let other = SchemaSpec::new("b", "v1")
            .add_create_statement(engine, "CREATE TABLE schema_b (id BIGINT PRIMARY KEY)");
        let third = SchemaSpec::new("c", "v2")
            .add_create_statement(engine, "CREATE TABLE schema_c (id BIGINT PRIMARY KEY)");
        let (other_result, third_result) =
            tokio::join!(register_schema(&db, &other), register_schema(&db, &third));
        other_result.unwrap();
        third_result.unwrap();
        assert_eq!(db.stored_version("c").await.unwrap().as_deref(), Some("v2"));
        assert_eq!(db.stored_version("b").await.unwrap().as_deref(), Some("v1"));
        let mismatch = SchemaSpec::new("a", "2");
        let error = register_schema(&db, &mismatch).await.unwrap_err();
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::SchemaMismatch);
        assert_eq!(db.stored_version("a").await.unwrap().as_deref(), Some("1"));
    })
    .await;
}
