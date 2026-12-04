#![cfg(feature = "mysql")]
use sc_runtime_db_sqlx::{MySqlDatabase, MySqlOpenOptions};
use sc_storage::conformance;
use sqlx::{Connection, Executor, MySqlConnection};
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
    F: FnOnce(MySqlDatabase) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    with_database_options(MySqlOpenOptions::default(), test).await;
}
async fn with_database_options<F, Fut>(options: MySqlOpenOptions, test: F)
where
    F: FnOnce(MySqlDatabase) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    with_database_url(options, |db, _| test(db)).await;
}
async fn with_database_url<F, Fut>(options: MySqlOpenOptions, test: F)
where
    F: FnOnce(MySqlDatabase, String) -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let url = std::env::var("SC_SQLX_MYSQL_URL")
        .expect("SC_SQLX_MYSQL_URL is required for live MySQL tests");
    let (prefix, _) = url.rsplit_once('/').expect("URL must include a database");
    let name = format!(
        "sc_mysql_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut admin = bounded(MySqlConnection::connect(&url), "admin connection")
        .await
        .expect("connect to MySQL");
    bounded(
        admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE `{name}`"
        )))),
        "database creation",
    )
    .await
    .expect("create isolated database");
    let isolated = format!("{prefix}/{name}");
    let db = bounded(MySqlDatabase::open(&isolated, options), "isolated pool")
        .await
        .expect("open isolated database");
    let mut conn = bounded(MySqlConnection::connect(&isolated), "fixture connection")
        .await
        .expect("connect fixture");
    for sql in conformance::MYSQL_CREATE_STATEMENTS {
        bounded(conn.execute(*sql), "conformance table creation")
            .await
            .expect("create conformance table");
    }
    bounded(conn.execute("CREATE VIEW isolation_view AS SELECT CAST(1 AS SIGNED) AS id, (SELECT ISOLATION_LEVEL FROM performance_schema.events_transactions_current WHERE THREAD_ID = (SELECT THREAD_ID FROM performance_schema.threads WHERE PROCESSLIST_ID = CONNECTION_ID())) AS level"), "isolation view creation").await.expect("create isolation view");
    bounded(
        conn.execute(
            "CREATE TABLE unique_names (id BIGINT PRIMARY KEY, name VARCHAR(191) NOT NULL UNIQUE)",
        ),
        "unique constraint fixture",
    )
    .await
    .expect("create unique fixture");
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
            "DROP DATABASE `{name}`"
        )))),
        "database removal",
    )
    .await
    .expect("drop isolated database");
    bounded(admin.close(), "admin close")
        .await
        .expect("close admin connection");
    outcome
        .expect("live MySQL test exceeded guard")
        .expect("live MySQL test failed");
}
macro_rules! cases {
    ($($name:ident),+ $(,)?) => { $(
        #[tokio::test]
        #[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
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
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn transaction_ignored_statement_error() {
    with_database(|db| async move {
        conformance::transaction_ignored_statement_error(&db, false)
            .await
            .expect("storage conformance");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn swallowed_deadlock_does_not_report_a_commit() {
    use sc_storage::conformance::Item;
    use sc_storage::{
        AtomicStorage, Storage, StorageErrorKind, StorageValue, TransactionMode, TransactionSpec,
    };
    use std::sync::Arc;

    fn row(id: i64, label: &str) -> Item {
        Item {
            id,
            label: label.into(),
            score: None,
            ratio: 0.0,
        }
    }
    let options = MySqlOpenOptions {
        serialization_retries: 0,
        ..Default::default()
    };
    with_database_options(options, |db| async move {
        for id in [1, 2, 10, 20] {
            Storage::<Item>::write(&db, &row(id, "before")).await.expect("seed row");
        }
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let spec = TransactionSpec::new("deadlock", TransactionMode::ReadWrite);
        let run = |first: i64, second: i64, marker: i64, label: &'static str| {
            let barrier = Arc::clone(&barrier);
            let db = &db;
            let spec = &spec;
            async move {
                db.transaction(spec, move |tx| {
                    let barrier = Arc::clone(&barrier);
                    Box::pin(async move {
                        tx.write(&row(first, label)).await?;
                        tx.write(&row(marker, label)).await?;
                        barrier.wait().await;
                        let _ignored = tx.write(&row(second, label)).await;
                        Ok(())
                    })
                }).await
            }
        };
        let (left, right) = tokio::join!(run(1, 2, 10, "left"), run(2, 1, 20, "right"));
        let (victim, winner) = match (left, right) {
            (Err(error), Ok(())) => (error, "right"),
            (Ok(()), Err(error)) => (error, "left"),
            other => panic!("expected one deadlock victim, got {other:?}"),
        };
        assert_eq!(victim.kind(), StorageErrorKind::Conflict);
        let source = std::error::Error::source(&victim).and_then(|e| e.downcast_ref::<sqlx::Error>());
        assert!(matches!(source, Some(sqlx::Error::Database(e)) if e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>().is_some_and(|e| e.number() == 1213)));
        for (id, expected) in [(10, if winner == "left" { "left" } else { "before" }), (20, if winner == "right" { "right" } else { "before" })] {
            assert_eq!(Storage::<Item>::read(&db, &[StorageValue::Integer(id)]).await.expect("read marker"), Some(row(id, expected)));
        }
    }).await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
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
#[ignore = "requires SC_SQLX_MYSQL_URL and a real server"]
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
#[ignore = "requires SC_SQLX_MYSQL_URL and a real server"]
async fn constraint_failure_is_typed() {
    with_database(|db| async move {
        conformance::constraint_failure_is_typed(&db, "DBSX.CONSTRAINT")
            .await
            .expect("constraint conformance");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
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
        assert_eq!(level.to_ascii_lowercase(), "serializable");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn write_rejects_conflicting_non_key_unique_value() {
    use sc_storage::{Storage, StorageError, StorageErrorKind, StorageRow, StorageValue};
    #[derive(Debug, PartialEq)]
    struct Named {
        id: i64,
        name: String,
    }
    impl StorageRow for Named {
        const TABLE: &'static str = "unique_names";
        const COLUMNS: &'static [&'static str] = &["id", "name"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(self.id),
                StorageValue::Text(self.name.clone()),
            ])
        }
        fn decode(v: Vec<StorageValue>) -> Result<Self, StorageError> {
            match v.as_slice() {
                [StorageValue::Integer(id), StorageValue::Text(name)] => Ok(Self {
                    id: *id,
                    name: name.clone(),
                }),
                _ => Err(StorageError::new(
                    StorageErrorKind::Other,
                    "TEST.DECODE",
                    "invalid row",
                    false,
                    "inspect",
                )),
            }
        }
    }
    with_database(|db| async move {
        db.write(&Named {
            id: 1,
            name: "first".into(),
        })
        .await
        .expect("first row");
        db.write(&Named {
            id: 2,
            name: "second".into(),
        })
        .await
        .expect("second row");
        let error = db
            .write(&Named {
                id: 1,
                name: "second".into(),
            })
            .await
            .expect_err("conflicting unique name must fail");
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
        let error = db
            .write(&Named {
                id: 3,
                name: "second".into(),
            })
            .await
            .expect_err("other-key collision must fail");
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
        assert_eq!(
            Storage::<Named>::read(&db, &[StorageValue::Integer(3)])
                .await
                .expect("read absent key"),
            None
        );
        let row = Storage::<Named>::read(&db, &[StorageValue::Integer(1)])
            .await
            .expect("read first row");
        assert_eq!(
            row,
            Some(Named {
                id: 1,
                name: "first".into()
            })
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn float_upsert_accepts_mysql_rounding() {
    use sc_storage::{
        SchemaSpec, Storage, StorageEngine, StorageError, StorageErrorKind, StorageRow,
        StorageValue, register_schema,
    };
    #[derive(Debug, PartialEq)]
    struct FloatRow {
        id: i64,
        value: f64,
    }
    impl StorageRow for FloatRow {
        const TABLE: &'static str = "float_rows";
        const COLUMNS: &'static [&'static str] = &["id", "value"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![
                StorageValue::Integer(self.id),
                StorageValue::Real(self.value),
            ])
        }
        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [StorageValue::Integer(id), StorageValue::Real(value)] => Ok(Self {
                    id: *id,
                    value: *value,
                }),
                _ => Err(StorageError::new(
                    StorageErrorKind::Other,
                    "TEST.DECODE",
                    "invalid row",
                    false,
                    "inspect",
                )),
            }
        }
    }
    with_database(|db| async move {
        let spec = SchemaSpec::new("float-test", "1").add_create_statement(
            StorageEngine::MySql,
            "CREATE TABLE IF NOT EXISTS float_rows (id BIGINT PRIMARY KEY, value FLOAT NOT NULL)",
        );
        register_schema(&db, &spec)
            .await
            .expect("create float table");
        db.write(&FloatRow { id: 1, value: 0.1 })
            .await
            .expect("insert float");
        db.write(&FloatRow { id: 1, value: 0.2 })
            .await
            .expect("replace float");
        assert_eq!(
            Storage::<FloatRow>::read(&db, &[StorageValue::Integer(1)])
                .await
                .expect("read float"),
            Some(FloatRow {
                id: 1,
                value: f64::from(0.2_f32)
            })
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn schema_registration_creates_owners_concurrently_and_refuses_version_mismatch() {
    use sc_storage::{SchemaDriver, SchemaSpec, StorageEngine, register_schema};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let engine = StorageEngine::MySql;
        assert_eq!(db.stored_version("a").await.unwrap(), None);
        let failed_create = SchemaSpec::new("a", "1")
            .add_create_statement(
                engine,
                "CREATE TABLE IF NOT EXISTS schema_a (id BIGINT PRIMARY KEY)",
            )
            .add_create_statement(engine, "THIS IS NOT SQL");
        let error = register_schema(&db, &failed_create).await.unwrap_err();
        assert_eq!(error.code(), "DBSX.SCHEMA_STEP_INCOMPLETE");
        assert!(error.retryable());
        assert!(error.recovery().contains("may have been applied"));
        assert_eq!(db.stored_version("a").await.unwrap(), None);
        let create = SchemaSpec::new("a", "1")
            .add_create_statement(
                engine,
                "CREATE TABLE IF NOT EXISTS schema_a (id BIGINT PRIMARY KEY)",
            )
            .add_create_statement(
                engine,
                "CREATE TABLE IF NOT EXISTS schema_a2 (id BIGINT PRIMARY KEY)",
            );
        let (first, second) =
            tokio::join!(register_schema(&db, &create), register_schema(&db, &create));
        first.unwrap();
        second.unwrap();
        let mut catalog = MySqlConnection::connect(&url).await.unwrap();
        let columns: Vec<String> = sqlx::query_scalar("SELECT column_name FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'schema_versions' ORDER BY ordinal_position")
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
        let mismatch = SchemaSpec::new("a", "2");
        let error = register_schema(&db, &mismatch).await.unwrap_err();
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::SchemaMismatch);
        assert_eq!(db.stored_version("a").await.unwrap().as_deref(), Some("1"));
    })
    .await;
}
