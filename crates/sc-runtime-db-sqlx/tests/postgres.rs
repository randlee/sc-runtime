#![cfg(feature = "postgres")]
mod common;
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
    with_database_options(PostgresOpenOptions::default(), test).await;
}
async fn with_database_options<F, Fut>(options: PostgresOpenOptions, test: F)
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
    let db = bounded(PostgresDatabase::open(&isolated, options), "isolated pool")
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
async fn invalid_storage_inputs_are_validated_before_pool_acquisition() {
    let options = PostgresOpenOptions {
        max_connections: 1,
        ..Default::default()
    };
    with_database_options(options, |db, _url| async move {
        common::invalid_calls_precede_pool_acquisition(db).await;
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
async fn swallowed_serialization_error_preserves_conflict_on_next_operation() {
    use sc_storage::conformance::Item;
    use sc_storage::{
        AtomicStorage, Storage, StorageErrorKind, StorageValue, TransactionMode, TransactionSpec,
    };
    use std::sync::Arc;

    with_database_url(|_db, url| async move {
        let db = PostgresDatabase::open(
            &url,
            PostgresOpenOptions {
                serialization_retries: 0,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let original = Item {
            id: 1,
            label: "before".into(),
            score: None,
            ratio: 0.0,
        };
        db.write(&original).await.unwrap();
        let url: Arc<str> = url.into();
        let spec = TransactionSpec::new("swallowed-serialization", TransactionMode::ReadWrite);
        let result = db
            .transaction(&spec, |tx| {
                let url = Arc::clone(&url);
                Box::pin(async move {
                    tx.read::<Item>(&[StorageValue::Integer(1)]).await?.unwrap();
                    let mut external = PgConnection::connect(&url).await.unwrap();
                    external
                        .execute("UPDATE conformance_items SET label = 'external' WHERE id = 1")
                        .await
                        .unwrap();
                    external.close().await.unwrap();
                    let next = Item {
                        id: 1,
                        label: "victim".into(),
                        score: None,
                        ratio: 0.0,
                    };
                    let first = tx.write(&next).await.unwrap_err();
                    assert_eq!(first.kind(), StorageErrorKind::Conflict);
                    tx.read::<Item>(&[StorageValue::Integer(1)]).await?;
                    Ok(())
                })
            })
            .await;
        let error = result.unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::Conflict);
        let source =
            std::error::Error::source(&error).and_then(|e| e.downcast_ref::<sqlx::Error>());
        assert!(
            matches!(source, Some(sqlx::Error::Database(e)) if e.code().as_deref() == Some("40001"))
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real database server"]
async fn not_null_violation_is_a_constraint() {
    use sc_storage::conformance::Item;
    use sc_storage::{Storage, StorageErrorKind};
    with_database_url(|db, url| async move {
        let mut fixture = PgConnection::connect(&url).await.unwrap();
        fixture
            .execute("ALTER TABLE conformance_items ALTER COLUMN score SET NOT NULL")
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
        let source =
            std::error::Error::source(&error).and_then(|e| e.downcast_ref::<sqlx::Error>());
        assert!(
            matches!(source, Some(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23502"))
        );
        assert_eq!(
            error.kind(),
            StorageErrorKind::Constraint,
            "native NOT NULL refusal must be classified as a constraint"
        );
        conformance::not_null_violation_is_constraint(&db)
            .await
            .unwrap();
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn postgres_keyed_predicate_uses_btree_index() {
    with_database_url(|_, url| async move {
        let mut conn = bounded(PgConnection::connect(&url), "index probe connection")
            .await
            .expect("connect index probe");
        bounded(
            conn.execute(
                "CREATE TABLE key_predicate_index_probe (
                    id BIGINT PRIMARY KEY,
                    payload TEXT NOT NULL
                )",
            ),
            "index probe table creation",
        )
        .await
        .expect("create indexed probe table");
        bounded(
            conn.execute("INSERT INTO key_predicate_index_probe VALUES (42, 'x')"),
            "index probe rows",
        )
        .await
        .expect("populate indexed probe table");

        let mut tx = bounded(conn.begin(), "index probe transaction")
            .await
            .expect("begin index probe transaction");
        bounded(
            tx.execute("SET LOCAL enable_seqscan = off"),
            "disable sequential scans locally",
        )
        .await
        .expect("set local planner option");

        let plan = bounded(
            sqlx::query_scalar::<_, String>(
                "EXPLAIN (COSTS OFF)
                 SELECT payload FROM key_predicate_index_probe
                 WHERE id = $1",
            )
            .bind(42_i64)
            .fetch_all(&mut *tx),
            "key predicate index plan",
        )
        .await
        .expect("explain key predicate");
        assert!(
            plan.iter().any(|line| {
                line.contains("Index Scan")
                    || line.contains("Index Only Scan")
                    || line.contains("Bitmap Index Scan")
            }),
            "expected the keyed predicate to use its primary-key btree index; plan: {plan:#?}"
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn nullable_key_reads_and_deletes_same_row() {
    use sc_storage::{Storage, StorageError, StorageRow, StorageValue};

    struct NullableKey(String);
    impl StorageRow for NullableKey {
        const TABLE: &'static str = "nullable_key_probe";
        const COLUMNS: &'static [&'static str] = &["id", "payload"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];

        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            Ok(vec![StorageValue::Null, StorageValue::Text(self.0.clone())])
        }

        fn decode(values: Vec<StorageValue>) -> Result<Self, StorageError> {
            match values.as_slice() {
                [StorageValue::Null, StorageValue::Text(payload)] => Ok(Self(payload.clone())),
                _ => Err(StorageError::new(
                    sc_storage::StorageErrorKind::Other,
                    "TEST.DECODE",
                    "bad nullable key row",
                    false,
                    "inspect row",
                )),
            }
        }
    }

    with_database_url(|db, url| async move {
        let mut conn = bounded(
            PgConnection::connect(&url),
            "nullable key schema connection",
        )
        .await
        .expect("connect nullable key schema");
        bounded(
            conn.execute("CREATE TABLE nullable_key_probe (id BIGINT, payload TEXT NOT NULL)"),
            "nullable key schema creation",
        )
        .await
        .expect("create nullable key table");
        bounded(
            conn.execute(
                "CREATE UNIQUE INDEX nullable_key_probe_id_idx ON nullable_key_probe (id)",
            ),
            "nullable key index creation",
        )
        .await
        .expect("create nullable key index");

        db.write(&NullableKey("payload".into()))
            .await
            .expect("write row with NULL key");
        assert_eq!(
            Storage::<NullableKey>::read(&db, &[StorageValue::Null])
                .await
                .expect("read row with NULL key")
                .expect("NULL keyed row exists")
                .0,
            "payload"
        );
        assert!(
            Storage::<NullableKey>::delete(&db, &[StorageValue::Null])
                .await
                .expect("delete row with NULL key")
        );
        assert!(
            Storage::<NullableKey>::read(&db, &[StorageValue::Null])
                .await
                .expect("read deleted NULL keyed row")
                .is_none()
        );
    })
    .await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn writing_a_null_key_twice_replaces_the_row() {
    with_database_url(|db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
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
#[ignore = "requires SC_SQLX_POSTGRES_URL and a real PostgreSQL server"]
async fn composite_nullable_key_preserves_full_identity() {
    with_database_url(|db, url| async move {
        let mut conn = bounded(PgConnection::connect(&url), "composite nullable key fixture")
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
#[ignore = "requires a real postgres server"]
async fn concurrent_null_key_writes_are_serialized() {
    with_database_url(|db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)")
            .await
            .unwrap();
        let lock = i64::from(std::process::id()) + 7_000_000;
        sqlx::query("SELECT pg_advisory_lock($1)").bind(lock).execute(&mut conn).await.unwrap();
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE FUNCTION wait_before_null_insert() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock_shared({lock}); RETURN NEW; END $$; CREATE TRIGGER wait_before_null_insert BEFORE INSERT ON nullable_write_probe FOR EACH ROW EXECUTE FUNCTION wait_before_null_insert();")))).await.unwrap();
        let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let tasks = common::start_null_key_writers(db.clone(), attempts.clone());
        bounded(async {
            loop {
                let waiters: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_locks WHERE locktype = 'advisory' AND objid = $1::oid AND NOT granted").bind(lock as i32).fetch_one(&mut conn).await.unwrap();
                if waiters == 2 { break; }
                tokio::task::yield_now().await;
            }
        }, "both inserts wait at advisory lock").await;
        sqlx::query("SELECT pg_advisory_unlock($1)").bind(lock).execute(&mut conn).await.unwrap();
        common::finish_null_key_writers(&db, tasks).await;
        assert!(attempts.load(std::sync::atomic::Ordering::SeqCst) > 2, "one transaction was retried");
    })
    .await;
}

#[tokio::test]
#[ignore = "requires a real postgres server"]
async fn null_key_insert_refuses_existing_row() {
    with_database_url(|db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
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
#[ignore = "requires a real PostgreSQL server"]
async fn killed_null_writer_rolls_back_delete() {
    use sc_storage::{Storage, conformance::NullableWrite};
    with_database_url(|db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)").await.unwrap();
        db.write(&NullableWrite { payload: "old".into() }).await.unwrap();
        let lock = i64::from(std::process::id()) + 8_000_000;
        sqlx::query("SELECT pg_advisory_lock($1)").bind(lock).execute(&mut conn).await.unwrap();
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE FUNCTION wait_before_null_insert() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock_shared({lock}); RETURN NEW; END $$; CREATE TRIGGER wait_before_null_insert BEFORE INSERT ON nullable_write_probe FOR EACH ROW EXECUTE FUNCTION wait_before_null_insert();")))).await.unwrap();
        let writer = common::start_one_null_writer(db.clone());
        let pid: i32 = bounded(async {
            loop {
                let pid: Option<i32> = sqlx::query_scalar("SELECT pid FROM pg_locks WHERE locktype = 'advisory' AND objid = $1::oid AND NOT granted").bind(lock as i32).fetch_optional(&mut conn).await.unwrap();
                if let Some(pid) = pid { break pid; }
                tokio::task::yield_now().await;
            }
        }, "writer waits inside trigger").await;
        let terminated: bool = sqlx::query_scalar("SELECT pg_terminate_backend($1)").bind(pid).fetch_one(&mut conn).await.unwrap();
        assert!(terminated);
        sqlx::query("SELECT pg_advisory_unlock($1)").bind(lock).execute(&mut conn).await.unwrap();
        let error = writer.await.unwrap().unwrap_err();
        assert_eq!((error.kind(), error.code()), (sc_storage::StorageErrorKind::Other, "DBSX.DATABASE"));
        assert_eq!(Storage::<NullableWrite>::read_all(&db).await.unwrap(), [NullableWrite { payload: "old".into() }]);
    }).await;
}

#[tokio::test]
#[ignore = "requires a live postgres server"]
async fn unsupported_stored_column_type_is_schema_mismatch() {
    use sc_storage::{Storage, StorageErrorKind, StorageValue};
    with_database_url(|db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
        conn.execute(
            "CREATE TABLE unsupported_probe (id BIGINT PRIMARY KEY, value BOOLEAN NOT NULL)",
        )
        .await
        .unwrap();
        conn.execute("INSERT INTO unsupported_probe (id, value) VALUES (1, TRUE)")
            .await
            .unwrap();
        let error = Storage::<common::UnsupportedRow>::read(&db, &[StorageValue::Integer(1)])
            .await
            .unwrap_err();
        assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    })
    .await;
}

async fn dropped_null_write_rolls_back(second_write: bool) {
    use sc_storage::conformance::NullableWrite;
    use sc_storage::{AtomicStorage, Storage, StorageErrorKind, TransactionMode, TransactionSpec};
    let options = PostgresOpenOptions {
        max_connections: 1,
        serialization_retries: 0,
        ..PostgresOpenOptions::default()
    };
    with_database_options(options, move |db, url| async move {
        let mut conn = PgConnection::connect(&url).await.unwrap();
        conn.execute("CREATE TABLE nullable_write_probe (id BIGINT UNIQUE, payload TEXT NOT NULL)").await.unwrap();
        conn.execute("INSERT INTO nullable_write_probe VALUES (NULL, 'old')").await.unwrap();
        let lock = 8_400_000_i64 + i64::from(std::process::id()) * 2 + i64::from(second_write);
        sqlx::query("SELECT pg_advisory_lock($1)").bind(lock).execute(&mut conn).await.unwrap();
        conn.execute(sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE FUNCTION gate_dropped_delete() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_advisory_xact_lock_shared({lock}); RETURN OLD; END $$; CREATE TRIGGER gate_dropped_delete BEFORE DELETE ON nullable_write_probe FOR EACH ROW EXECUTE FUNCTION gate_dropped_delete();")))).await.unwrap();
        let (drop_tx, drop_rx) = tokio::sync::oneshot::channel::<()>();
        let (dropped_tx, dropped_rx) = tokio::sync::oneshot::channel::<()>();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel::<()>();
        let mut slot = Some((drop_rx, dropped_tx, resume_rx));
        let task_db = db.clone();
        let task = tokio::spawn(async move {
            task_db.transaction(&TransactionSpec::new("dropped_write", TransactionMode::ReadWrite), move |tx| {
                let (drop_rx, dropped_tx, resume_rx) = slot.take().expect("one run");
                Box::pin(async move {
                    let row = NullableWrite { payload: "new".into() };
                    tokio::select! { r = tx.write(&row) => panic!("write finished before release: {r:?}"), _ = drop_rx => {} }
                    dropped_tx.send(()).unwrap();
                    resume_rx.await.unwrap();
                    if second_write { tx.write(&NullableWrite { payload: "later".into() }).await?; }
                    Ok(())
                })
            }).await
        });
        bounded(async { loop {
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_locks WHERE locktype = 'advisory' AND objid = $1::oid AND NOT granted").bind(lock as i32).fetch_one(&mut conn).await.unwrap();
            if n == 1 { break; } tokio::task::yield_now().await;
        }}, "delete reaches trigger").await;
        drop_tx.send(()).unwrap();
        bounded(dropped_rx, "operation dropped").await.unwrap();
        sqlx::query("SELECT pg_advisory_unlock($1)").bind(lock).execute(&mut conn).await.unwrap();
        resume_tx.send(()).unwrap();
        let result = bounded(task, "transaction finishes").await.unwrap();
        let rows = Storage::<NullableWrite>::read_all(&db).await.unwrap();
        let error = result.expect_err(&format!("dropped operation committed; rows={rows:?}"));
        assert_eq!((error.code(), error.kind(), error.retryable()), ("STO.INCOMPLETE_OPERATION", StorageErrorKind::Other, false));
        assert_eq!(rows, [NullableWrite { payload: "old".into() }]);
        db.transaction(&TransactionSpec::new("reuse", TransactionMode::ReadOnly), |tx| Box::pin(async move {
            let row = tx.read::<NullableWrite>(&[sc_storage::StorageValue::Null]).await?;
            assert!(row.is_some()); Ok(())
        })).await.unwrap();
    }).await;
}

#[tokio::test]
#[ignore = "requires a real PostgreSQL server"]
async fn dropped_null_key_write_fails_and_rolls_back() {
    dropped_null_write_rolls_back(false).await;
}
#[tokio::test]
#[ignore = "requires a real PostgreSQL server"]
async fn dropped_null_key_write_stays_failed_after_later_write() {
    dropped_null_write_rolls_back(true).await;
}
