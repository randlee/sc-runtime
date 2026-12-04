#![cfg(feature = "mysql")]
mod common;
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
async fn missing_schema_is_schema_mismatch() {
    with_database(|db| async move {
        conformance::missing_schema_is_schema_mismatch(
            &db,
            &common::SchemaRow::<false>,
            &common::SchemaRow::<true>,
        )
        .await
        .expect("schema mismatch conformance");
    })
    .await;
}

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
                        let attempted = tx.write(&row(second, label)).await;
                        if attempted.is_err() {
                            let after = tx.write(&row(marker + 100, label)).await;
                            assert_eq!(after.unwrap_err().kind(), StorageErrorKind::Conflict, "post-deadlock write must return the original conflict");
                        }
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
        for id in [110, 120] {
            assert_eq!(Storage::<Item>::read(&db, &[StorageValue::Integer(id)]).await.expect("read post-deadlock marker"), None);
        }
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
#[ignore = "requires a real database server"]
async fn not_null_violation_is_a_constraint() {
    use sc_storage::conformance::Item;
    use sc_storage::{Storage, StorageErrorKind};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut fixture = MySqlConnection::connect(&url).await.unwrap();
        fixture
            .execute("ALTER TABLE conformance_items MODIFY score BIGINT NOT NULL")
            .await
            .unwrap();
        fixture.close().await.unwrap();
        let row = Item {
            id: 1,
            label: "null score".into(),
            score: None,
            ratio: 0.0,
        };
        let error = db.write(&row).await.unwrap_err();
        let source = std::error::Error::source(&error).and_then(|e| e.downcast_ref::<sqlx::Error>());
        assert!(matches!(source, Some(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23000") && e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>().is_some_and(|e| e.number() == 1048)));
        assert_eq!(
            error.kind(),
            StorageErrorKind::Constraint,
            "native NOT NULL refusal must be classified as a constraint"
        );
        conformance::not_null_violation_is_constraint(&db).await.unwrap();
    })
    .await;
}

#[derive(Clone, Debug, PartialEq)]
struct CaseSpelling {
    id: i64,
    label: String,
}

impl sc_storage::StorageRow for CaseSpelling {
    const TABLE: &'static str = "case_spelling";
    const COLUMNS: &'static [&'static str] = &["id", "label"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];

    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_storage::StorageError> {
        Ok(vec![
            sc_storage::StorageValue::Integer(self.id),
            sc_storage::StorageValue::Text(self.label.clone()),
        ])
    }

    fn decode(values: Vec<sc_storage::StorageValue>) -> Result<Self, sc_storage::StorageError> {
        match <[sc_storage::StorageValue; 2]>::try_from(values) {
            Ok(
                [
                    sc_storage::StorageValue::Integer(id),
                    sc_storage::StorageValue::Text(label),
                ],
            ) => Ok(Self { id, label }),
            _ => Err(sc_storage::StorageError::new(
                sc_storage::StorageErrorKind::Other,
                "STO.INVALID_VALUE",
                "invalid case spelling row",
                false,
                "Correct the row.",
            )),
        }
    }
}

#[tokio::test]
#[ignore = "requires a real database server"]
async fn column_names_are_case_insensitive() {
    use sc_storage::{Filter, Order, Storage};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut fixture = MySqlConnection::connect(&url).await.unwrap();
        fixture
            .execute("CREATE TABLE case_spelling (ID BIGINT PRIMARY KEY, LABEL VARCHAR(191) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL)")
            .await
            .unwrap();
        fixture.close().await.unwrap();

        let upper = CaseSpelling {
            id: 2,
            label: "A".into(),
        };
        let lower = CaseSpelling {
            id: 1,
            label: "a".into(),
        };
        db.write(&upper).await.unwrap();
        db.write(&lower).await.unwrap();
        let mut rows = Storage::<CaseSpelling>::read_all(&db).await.unwrap();
        rows.sort_by_key(|row| row.id);
        assert_eq!(rows, [lower.clone(), upper.clone()]);
        let found = Storage::<CaseSpelling>::read_where(
            &db,
            &Filter::new(vec![]).unwrap(),
            &Order::new::<CaseSpelling>("label", false).unwrap(),
            std::num::NonZeroU32::new(10).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(found, [upper, lower]);
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn invalid_storage_inputs_are_validated_before_pool_acquisition() {
    let options = MySqlOpenOptions {
        max_connections: 1,
        ..Default::default()
    };
    with_database_options(options, |db| async move {
        common::invalid_calls_precede_pool_acquisition(db).await;
    })
    .await;
}

#[derive(Clone, Debug, PartialEq)]
struct ExactComposite {
    tenant: String,
    name: String,
    label: String,
}
impl sc_storage::StorageRow for ExactComposite {
    const TABLE: &'static str = "exact_composite";
    const COLUMNS: &'static [&'static str] = &["tenant", "name", "label"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "name"];
    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_storage::StorageError> {
        use sc_storage::StorageValue::Text;
        Ok(vec![
            Text(self.tenant.clone()),
            Text(self.name.clone()),
            Text(self.label.clone()),
        ])
    }
    fn decode(values: Vec<sc_storage::StorageValue>) -> Result<Self, sc_storage::StorageError> {
        use sc_storage::StorageValue::Text;
        match <[sc_storage::StorageValue; 3]>::try_from(values) {
            Ok([Text(tenant), Text(name), Text(label)]) => Ok(Self {
                tenant,
                name,
                label,
            }),
            _ => Err(sc_storage::StorageError::new(
                sc_storage::StorageErrorKind::Other,
                "TEST.ROW",
                "unexpected row",
                false,
                "inspect row",
            )),
        }
    }
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn equality_prefilter_preserves_binary_matches_and_composite_key_bindings() {
    use sc_storage::{Condition, Filter, FilterOperator, Order, Storage, StorageValue};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE exact_composite (tenant VARCHAR(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin NOT NULL, name VARCHAR(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin NOT NULL, label VARCHAR(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL, PRIMARY KEY (tenant,name), INDEX by_label (label))").await.unwrap();
        conn.close().await.unwrap();
        let rows: Vec<_> = [("team", "value", "tag"), ("team", "VALUE", "TAG"), ("team", "value ", "tag "), ("value", "team", "other")]
            .into_iter().map(|(tenant,name,label)| ExactComposite { tenant: tenant.into(), name: name.into(), label: label.into() }).collect();
        for row in &rows { db.write(row).await.unwrap(); }
        let keys = |tenant: &str, name: &str| vec![StorageValue::Text(tenant.into()), StorageValue::Text(name.into())];
        let get = Storage::<ExactComposite>::read(&db, &keys("team", "value")).await.unwrap();
        assert_eq!(get, Some(rows[0].clone()));
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("team", "VALUE")).await.unwrap(), Some(rows[1].clone()));
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("team", "value ")).await.unwrap(), Some(rows[2].clone()));
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("value", "team")).await.unwrap(), Some(rows[3].clone()));
        let filter = Filter::new(vec![Condition::new::<ExactComposite>("label", FilterOperator::Eq, vec![StorageValue::Text("tag".into())]).unwrap()]).unwrap();
        let found = Storage::<ExactComposite>::read_where(&db, &filter, &Order::new::<ExactComposite>("name", false).unwrap(), std::num::NonZeroU32::new(10).unwrap()).await.unwrap();
        assert_eq!(found, vec![rows[0].clone()], "case-insensitive and space-padded candidates are rejected by the binary guard");
        assert!(Storage::<ExactComposite>::delete(&db, &keys("team", "value")).await.unwrap());
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("team", "value")).await.unwrap(), None);
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("team", "VALUE")).await.unwrap(), Some(rows[1].clone()));
        assert_eq!(Storage::<ExactComposite>::read(&db, &keys("team", "value ")).await.unwrap(), Some(rows[2].clone()));
    }).await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn writing_a_null_key_twice_replaces_the_row() {
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)")
            .await
            .unwrap();
        let result = sc_storage::conformance::nullable_key_write_replaces(&db).await;
        let rows: (i64, Option<String>) =
            sqlx::query_as("SELECT count(*), max(payload) FROM nullable_write_probe")
                .fetch_one(&mut conn)
                .await
                .unwrap();
        assert_eq!(rows, (1, Some("second".into())), "second write: {result:?}");
        result.unwrap();
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn composite_nullable_key_preserves_full_identity() {
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = bounded(MySqlConnection::connect(&url), "composite nullable key fixture")
            .await
            .unwrap();
        bounded(
            conn.execute("CREATE TABLE nullable_composite_probe (nullable_id BIGINT, id BIGINT NOT NULL, payload TEXT NOT NULL, UNIQUE(nullable_id,id))"),
            "composite nullable key table",
        ).await.unwrap();
        common::composite_nullable_key_preserves_full_identity(&db).await.unwrap();
    }).await;
}

#[tokio::test]
#[ignore = "requires a real mysql server"]
async fn concurrent_null_key_writes_are_serialized() {
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)")
            .await
            .unwrap();
        let lock = format!("sc_nullable_{}", std::process::id());
        let acquired: Option<i32> = sqlx::query_scalar("SELECT GET_LOCK(?, 60)").bind(&lock).fetch_one(&mut conn).await.unwrap();
        assert_eq!(acquired, Some(1));
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE TRIGGER wait_before_null_insert BEFORE INSERT ON nullable_write_probe FOR EACH ROW BEGIN DECLARE held INT; SELECT GET_LOCK('{lock}', 60) INTO held; DO RELEASE_LOCK('{lock}'); END")))).await.unwrap();
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let deadlocks_before: i64 = sqlx::query_scalar("SELECT count FROM information_schema.innodb_metrics WHERE name = 'lock_deadlocks'").fetch_one(&mut conn).await.unwrap();
        let tasks = common::start_null_key_writers(db.clone(), attempts.clone());
        bounded(async {
            loop {
                let waiters: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.processlist WHERE db = DATABASE() AND state = 'User lock'").fetch_one(&mut conn).await.unwrap();
                if waiters == 2 { break; }
                tokio::task::yield_now().await;
            }
        }, "both inserts wait at user lock").await;
        sqlx::query("SELECT RELEASE_LOCK(?)").bind(&lock).execute(&mut conn).await.unwrap();
        common::finish_null_key_writers(&db, tasks).await;
        assert!(attempts.load(std::sync::atomic::Ordering::SeqCst) > 2, "one transaction was retried");
        let deadlocks_after: i64 = sqlx::query_scalar("SELECT count FROM information_schema.innodb_metrics WHERE name = 'lock_deadlocks'").fetch_one(&mut conn).await.unwrap();
        assert!(deadlocks_after > deadlocks_before, "a real InnoDB deadlock occurred");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real mysql server"]
async fn null_key_insert_refuses_existing_row() {
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)")
            .await
            .unwrap();
        sc_storage::conformance::nullable_key_insert_refuses_duplicate(&db)
            .await
            .unwrap();
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn failed_null_key_write_preserves_prior_row_when_error_is_swallowed() {
    use sc_storage::conformance::NullableWrite;
    use sc_storage::{AtomicStorage, Storage, TransactionMode, TransactionSpec};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL CHECK (payload <> 'bad'))").await.unwrap();
        db.write(&NullableWrite { payload: "good".into() }).await.unwrap();
        let spec = TransactionSpec::new("swallow_constraint", TransactionMode::ReadWrite);
        db.transaction(&spec, |tx| Box::pin(async move {
            let error = tx.write(&NullableWrite { payload: "bad".into() }).await.unwrap_err();
            assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
            Ok(())
        })).await.unwrap();
        assert_eq!(Storage::<NullableWrite>::read_all(&db).await.unwrap(), [NullableWrite { payload: "good".into() }]);
    }).await;
}

#[tokio::test]
#[ignore = "requires a real mysql server"]
async fn killed_null_writer_rolls_back_delete() {
    use sc_storage::{Storage, conformance::NullableWrite};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)").await.unwrap();
        db.write(&NullableWrite { payload: "old".into() }).await.unwrap();
        let lock = format!("sc_null_kill_{}", std::process::id());
        let acquired: Option<i32> = sqlx::query_scalar("SELECT GET_LOCK(?, 60)").bind(&lock).fetch_one(&mut conn).await.unwrap();
        assert_eq!(acquired, Some(1));
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE TRIGGER wait_before_null_insert BEFORE INSERT ON nullable_write_probe FOR EACH ROW BEGIN DECLARE held INT; SELECT GET_LOCK('{lock}', 60) INTO held; DO RELEASE_LOCK('{lock}'); END")))).await.unwrap();
        let writer = common::start_one_null_writer(db.clone());
        let id: u64 = bounded(async {
            loop {
                let id: Option<u64> = sqlx::query_scalar("SELECT ID FROM information_schema.processlist WHERE db = DATABASE() AND state = 'User lock'").fetch_optional(&mut conn).await.unwrap();
                if let Some(id) = id { break id; }
                tokio::task::yield_now().await;
            }
        }, "writer waits inside trigger").await;
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("KILL CONNECTION {id}")))).await.unwrap();
        sqlx::query("SELECT RELEASE_LOCK(?)").bind(&lock).execute(&mut conn).await.unwrap();
        let error = writer.await.unwrap().unwrap_err();
        assert_eq!((error.kind(), error.code()), (sc_storage::StorageErrorKind::Other, "DBSX.DATABASE"));
        assert_eq!(Storage::<NullableWrite>::read_all(&db).await.unwrap(), [NullableWrite { payload: "old".into() }]);
    }).await;
}

#[derive(Debug)]
struct FixedCharRow {
    id: i64,
    value: String,
}
impl sc_storage::StorageRow for FixedCharRow {
    const TABLE: &'static str = "fixed_char_probe";
    const COLUMNS: &'static [&'static str] = &["id", "value"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_storage::StorageError> {
        Ok(vec![
            sc_storage::StorageValue::Integer(self.id),
            sc_storage::StorageValue::Text(self.value.clone()),
        ])
    }
    fn decode(values: Vec<sc_storage::StorageValue>) -> Result<Self, sc_storage::StorageError> {
        match <[sc_storage::StorageValue; 2]>::try_from(values) {
            Ok(
                [
                    sc_storage::StorageValue::Integer(id),
                    sc_storage::StorageValue::Text(value),
                ],
            ) => Ok(Self { id, value }),
            _ => Err(sc_storage::StorageError::new(
                sc_storage::StorageErrorKind::Other,
                "TEST.DECODE",
                "unexpected row",
                false,
                "Inspect row.",
            )),
        }
    }
}

#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn rejected_write_does_not_leave_a_committed_row() {
    use sc_storage::Storage;
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute(
            "CREATE TABLE fixed_char_probe (id BIGINT PRIMARY KEY, value CHAR(5) NOT NULL)",
        )
        .await
        .unwrap();
        let result = db
            .write(&FixedCharRow {
                id: 1,
                value: "a ".into(),
            })
            .await;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fixed_char_probe")
            .fetch_one(&mut conn)
            .await
            .unwrap();
        let error = result.expect_err("CHAR trimming is refused");
        assert_eq!(
            (error.kind(), error.code()),
            (sc_storage::StorageErrorKind::Constraint, "DBSX.CONSTRAINT")
        );
        assert_eq!(count, 0, "a refused write leaves no committed row");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn swallowed_verification_failure_does_not_commit_the_write() {
    use sc_storage::{AtomicStorage, TransactionMode, TransactionSpec};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute(
            "CREATE TABLE fixed_char_probe (id BIGINT PRIMARY KEY, value CHAR(5) NOT NULL)",
        )
        .await
        .unwrap();
        let spec = TransactionSpec::new("swallow_verify", TransactionMode::ReadWrite);
        db.transaction(&spec, |tx| {
            Box::pin(async move {
                let error = tx
                    .write(&FixedCharRow {
                        id: 1,
                        value: "a ".into(),
                    })
                    .await
                    .unwrap_err();
                assert_eq!(
                    (error.kind(), error.code()),
                    (sc_storage::StorageErrorKind::Constraint, "DBSX.CONSTRAINT")
                );
                Ok(())
            })
        })
        .await
        .unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fixed_char_probe")
            .fetch_one(&mut conn)
            .await
            .unwrap();
        assert_eq!(
            count, 0,
            "swallowed verification failure cannot commit the upsert"
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn cancelling_standalone_write_releases_its_transaction() {
    use sc_storage::Storage;
    let options = MySqlOpenOptions {
        max_connections: 1,
        ..MySqlOpenOptions::default()
    };
    with_database_url(options, |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE fixed_char_probe (id BIGINT PRIMARY KEY, value CHAR(5) NOT NULL)").await.unwrap();
        let lock = format!("sc_cancel_write_{}", std::process::id());
        let acquired: Option<i32> = sqlx::query_scalar("SELECT GET_LOCK(?, 60)").bind(&lock).fetch_one(&mut conn).await.unwrap();
        assert_eq!(acquired, Some(1));
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE TRIGGER wait_before_write BEFORE INSERT ON fixed_char_probe FOR EACH ROW BEGIN DECLARE held INT; SELECT GET_LOCK('{lock}', 60) INTO held; DO RELEASE_LOCK('{lock}'); END")))).await.unwrap();
        let worker_db = db.clone();
        let worker = tokio::spawn(async move { worker_db.write(&FixedCharRow { id: 1, value: "one".into() }).await });
        bounded(async {
            loop {
                let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.processlist WHERE db = DATABASE() AND state = 'User lock'").fetch_one(&mut conn).await.unwrap();
                if waiting == 1 { break; }
                tokio::task::yield_now().await;
            }
        }, "standalone write waits inside trigger").await;
        worker.abort();
        assert!(worker.await.unwrap_err().is_cancelled());
        sqlx::query("SELECT RELEASE_LOCK(?)").bind(&lock).execute(&mut conn).await.unwrap();
        db.write(&FixedCharRow { id: 2, value: "two".into() }).await.unwrap();
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM fixed_char_probe ORDER BY id").fetch_all(&mut conn).await.unwrap();
        assert_eq!(ids, [2], "aborted write rolled back and pooled connection remains usable");
    }).await;
}

#[tokio::test]
#[ignore = "requires a live mysql server"]
async fn unsupported_stored_column_type_is_schema_mismatch() {
    use sc_storage::{Storage, StorageErrorKind, StorageValue};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE unsupported_probe (id BIGINT PRIMARY KEY, value DATE NOT NULL)")
            .await
            .unwrap();
        conn.execute("INSERT INTO unsupported_probe (id, value) VALUES (1, '2020-01-01')")
            .await
            .unwrap();
        let error = Storage::<common::UnsupportedRow>::read(&db, &[StorageValue::Integer(1)])
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    })
    .await;
}

#[derive(Debug)]
struct MissingRequired;
impl sc_storage::StorageRow for MissingRequired {
    const TABLE: &'static str = "missing_required_probe";
    const COLUMNS: &'static [&'static str] = &["id"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<sc_storage::StorageValue>, sc_storage::StorageError> {
        Ok(vec![sc_storage::StorageValue::Integer(1)])
    }
    fn decode(_: Vec<sc_storage::StorageValue>) -> Result<Self, sc_storage::StorageError> {
        Ok(Self)
    }
}
#[tokio::test]
#[ignore = "requires a live mysql server"]
async fn missing_required_column_is_constraint() {
    use sc_storage::{Storage, StorageErrorKind};
    with_database_url(MySqlOpenOptions::default(), |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE missing_required_probe (id BIGINT PRIMARY KEY, required_value BIGINT NOT NULL)").await.unwrap();
        let error = db.write(&MissingRequired).await.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Constraint);
    }).await;
}

#[tokio::test]
#[ignore = "requires a real MySQL server and global-variable permission"]
async fn swallowed_lock_timeout_cannot_commit_after_engine_rollback() {
    use sc_storage::conformance::Item;
    use sc_storage::{AtomicStorage, Storage, StorageErrorKind, TransactionMode, TransactionSpec};
    use std::error::Error;
    fn row(id: i64) -> Item {
        Item {
            id,
            label: format!("row-{id}"),
            score: None,
            ratio: 0.0,
        }
    }
    let url = std::env::var("SC_SQLX_MYSQL_URL").unwrap();
    let mut admin = MySqlConnection::connect(&url).await.unwrap();
    let original: u64 = sqlx::query_scalar("SELECT @@GLOBAL.innodb_lock_wait_timeout")
        .fetch_one(&mut admin)
        .await
        .unwrap();
    admin
        .execute("SET GLOBAL innodb_lock_wait_timeout = 1")
        .await
        .unwrap();
    let mut task = tokio::spawn(async move {
        with_database_url(MySqlOpenOptions::default(), |db, url| async move {
            let mut locker = MySqlConnection::connect(&url).await.unwrap();
            db.write(&row(2)).await.unwrap();
            locker.execute("START TRANSACTION").await.unwrap();
            locker.execute("UPDATE conformance_items SET label = 'locked' WHERE id = 2").await.unwrap();
            let spec = TransactionSpec::new("swallowed_lock_timeout", TransactionMode::ReadWrite);
            let result = db.transaction(&spec, |tx| Box::pin(async move {
                tx.write(&row(1)).await?;
                let error = tx.write(&row(2)).await.expect_err("held row reaches the engine lock deadline");
                assert_eq!(error.kind(), StorageErrorKind::Other);
                let _ = tx.write(&row(3)).await;
                Ok(())
            })).await;
            locker.execute("ROLLBACK").await.unwrap();
            let rows: Vec<i64> = sqlx::query_scalar("SELECT id FROM conformance_items ORDER BY id").fetch_all(&mut locker).await.unwrap();
            let error = result.expect_err(&format!("a swallowed lock timeout cannot commit a partial transaction; stored rows: {rows:?}"));
            let source = error.source().and_then(|source| source.downcast_ref::<sqlx::Error>()).unwrap();
            assert!(matches!(source, sqlx::Error::Database(e) if e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>().is_some_and(|e| e.number() == 1205)));
            assert_eq!(rows, [2], "no earlier or later write may commit");
        }).await;
    });
    let outcome = tokio::time::timeout(GUARD, &mut task).await;
    if outcome.is_err() {
        task.abort();
        let _ = task.await;
    }
    admin
        .execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "SET GLOBAL innodb_lock_wait_timeout = {original}"
        ))))
        .await
        .unwrap();
    outcome
        .expect("lock timeout test hang guard")
        .expect("lock timeout test failed");
}

async fn dropped_mysql_write_rolls_back(null_key: bool, second_write: bool) {
    use sc_storage::conformance::{Item, NullableWrite};
    use sc_storage::{AtomicStorage, StorageErrorKind, TransactionMode, TransactionSpec};
    async fn cancel<T: sc_storage::StorageRow>(
        tx: &mut sc_storage::Transaction<'_>,
        row: &T,
        drop_rx: tokio::sync::oneshot::Receiver<()>,
        dropped_tx: tokio::sync::oneshot::Sender<()>,
        resume_rx: tokio::sync::oneshot::Receiver<()>,
        second_write: bool,
    ) -> Result<(), sc_storage::StorageError> {
        tokio::select! { r = tx.write(row) => panic!("write finished before release: {r:?}"), _ = drop_rx => {} }
        dropped_tx.send(()).unwrap();
        resume_rx.await.unwrap();
        if second_write {
            tx.write(row).await?;
        }
        Ok(())
    }
    let options = MySqlOpenOptions {
        max_connections: 1,
        serialization_retries: 0,
        ..MySqlOpenOptions::default()
    };
    with_database_url(options, move |db, url| async move {
        let mut conn = MySqlConnection::connect(&url).await.unwrap();
        if null_key {
            conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)").await.unwrap();
            conn.execute("INSERT INTO nullable_write_probe VALUES (NULL, 'old')").await.unwrap();
        } else {
            conn.execute("INSERT INTO conformance_items VALUES (1, 'old', NULL, 0)").await.unwrap();
        }
        let lock = format!("sc_drop_{}_{}_{}", std::process::id(), u8::from(null_key), u8::from(second_write));
        let acquired: Option<i32> = sqlx::query_scalar("SELECT GET_LOCK(?, 60)").bind(&lock).fetch_one(&mut conn).await.unwrap();
        assert_eq!(acquired, Some(1));
        let (event, table) = if null_key { ("DELETE", "nullable_write_probe") } else { ("UPDATE", "conformance_items") };
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE TRIGGER gate_dropped_write BEFORE {event} ON {table} FOR EACH ROW BEGIN DECLARE held INT; SELECT GET_LOCK('{lock}', 60) INTO held; DO RELEASE_LOCK('{lock}'); END")))).await.unwrap();
        let (drop_tx, drop_rx) = tokio::sync::oneshot::channel::<()>();
        let (dropped_tx, dropped_rx) = tokio::sync::oneshot::channel::<()>();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel::<()>();
        let mut slot = Some((drop_rx, dropped_tx, resume_rx));
        let task_db = db.clone();
        let task = tokio::spawn(async move {
            task_db.transaction(&TransactionSpec::new("dropped_write", TransactionMode::ReadWrite), move |tx| {
                let (drop_rx, dropped_tx, resume_rx) = slot.take().expect("one run");
                Box::pin(async move {
                    if null_key { cancel(tx, &NullableWrite { payload: "new".into() }, drop_rx, dropped_tx, resume_rx, second_write).await }
                    else { cancel(tx, &Item { id: 1, label: "new".into(), score: None, ratio: 0.0 }, drop_rx, dropped_tx, resume_rx, second_write).await }
                })
            }).await
        });
        bounded(async { loop {
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.processlist WHERE db = DATABASE() AND state = 'User lock'").fetch_one(&mut conn).await.unwrap();
            if n == 1 { break; } tokio::task::yield_now().await;
        }}, "write reaches trigger").await;
        drop_tx.send(()).unwrap();
        bounded(dropped_rx, "operation dropped").await.unwrap();
        sqlx::query("SELECT RELEASE_LOCK(?)").bind(&lock).execute(&mut conn).await.unwrap();
        resume_tx.send(()).unwrap();
        let result = bounded(task, "transaction finishes").await.unwrap();
        let payload: Option<String> = if null_key {
            sqlx::query_scalar("SELECT payload FROM nullable_write_probe WHERE id IS NULL").fetch_optional(&mut conn).await.unwrap()
        } else {
            sqlx::query_scalar("SELECT label FROM conformance_items WHERE id = 1").fetch_optional(&mut conn).await.unwrap()
        };
        let error = result.expect_err(&format!("dropped operation committed; stored={payload:?}"));
        assert_eq!((error.code(), error.kind(), error.retryable()), ("STO.INCOMPLETE_OPERATION", StorageErrorKind::Other, false));
        assert_eq!(payload.as_deref(), Some("old"));
        db.transaction(&TransactionSpec::new("reuse", TransactionMode::ReadOnly), |tx| Box::pin(async move {
            if null_key { assert!(tx.read::<NullableWrite>(&[sc_storage::StorageValue::Null]).await?.is_some()); }
            else { assert!(tx.read::<Item>(&[sc_storage::StorageValue::Integer(1)]).await?.is_some()); }
            Ok(())
        })).await.unwrap();
    }).await;
}
#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn dropped_null_key_write_fails_and_rolls_back() {
    dropped_mysql_write_rolls_back(true, false).await;
}
#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn dropped_null_key_write_stays_failed_after_later_write() {
    dropped_mysql_write_rolls_back(true, true).await;
}
#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn dropped_nonnull_replace_fails_and_rolls_back() {
    dropped_mysql_write_rolls_back(false, false).await;
}
#[tokio::test]
#[ignore = "requires a real MySQL server"]
async fn dropped_nonnull_replace_stays_failed_after_later_write() {
    dropped_mysql_write_rolls_back(false, true).await;
}
