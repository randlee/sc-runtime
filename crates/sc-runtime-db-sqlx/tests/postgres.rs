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
    let mut task = tokio::spawn(test(db));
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
    transaction_commits_two_row_types,
    transaction_rolls_back_producer_error,
    transaction_handle_crud_and_queries,
    read_only_transaction_refuses_mutations,
    transaction_value_error_and_borrowed_producer
);

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn serializable_transactions_retry_with_a_fresh_producer() {
    use sc_storage::{
        AtomicStorage, Storage, StorageError, StorageErrorKind, StorageValue, TransactionMode,
        TransactionSpec,
    };
    use std::sync::Arc;
    with_database(|db| async move {
        let initial = conformance::Item {
            id: 1,
            label: "counter".into(),
            score: Some(0),
            ratio: 1.0,
        };
        db.write(&initial).await.expect("initial counter");
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let attempts = Arc::new(AtomicU64::new(0));
        let mut tasks = Vec::new();
        for _ in 0..2 {
            let db = db.clone();
            let barrier = barrier.clone();
            let attempts = attempts.clone();
            tasks.push(tokio::spawn(async move {
                let spec = TransactionSpec::new("concurrent update", TransactionMode::ReadWrite);
                let mut first = true;
                db.transaction(&spec, |tx| {
                    let wait = first;
                    first = false;
                    let barrier = barrier.clone();
                    let attempts = attempts.clone();
                    Box::pin(async move {
                        attempts.fetch_add(1, Ordering::SeqCst);
                        let mut row = tx
                            .read::<conformance::Item>(&[StorageValue::Integer(1)])
                            .await?
                            .expect("counter exists");
                        if wait {
                            tokio::time::timeout(GUARD, barrier.wait())
                                .await
                                .expect("both transactions did not read");
                        }
                        row.score = Some(row.score.unwrap_or(0) + 1);
                        tx.write(&row).await?;
                        Ok(())
                    })
                })
                .await
            }));
        }
        for task in tasks {
            tokio::time::timeout(GUARD, task)
                .await
                .expect("transaction join guard")
                .expect("transaction task")
                .expect("transaction result");
        }
        let row = Storage::<conformance::Item>::read(&db, &[StorageValue::Integer(1)])
            .await
            .expect("read counter")
            .expect("counter exists");
        assert_eq!(row.score, Some(2));
        assert!(attempts.load(Ordering::SeqCst) >= 3);
        let mut tries = 0;
        let error = db
            .transaction(
                &TransactionSpec::new("exhaust retries", TransactionMode::ReadWrite),
                |_| {
                    tries += 1;
                    Box::pin(async {
                        Err::<(), _>(StorageError::new(
                            StorageErrorKind::Conflict,
                            "TEST.CONFLICT",
                            "controlled conflict",
                            true,
                            "retry",
                        ))
                    })
                },
            )
            .await
            .expect_err("conflicts must exhaust");
        assert_eq!(tries, 4);
        assert_eq!(error.kind(), StorageErrorKind::Conflict);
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
