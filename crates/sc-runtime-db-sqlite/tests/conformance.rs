//! Runs the `sc-storage` conformance suite (REQ-STO-0006) against the real
//! asynchronous SQLite adapter. Each suite function gets its own test
//! and its own fresh temporary database, because every function requires both
//! suite tables to be empty. A failing case names itself in the test name.

#[cfg(feature = "async")]
const SQLITE_CREATE_STATEMENTS: &[&str] = &[
    r#"CREATE TABLE "conformance_items" ("id" INTEGER PRIMARY KEY CHECK ("id" >= 0), "label" TEXT NOT NULL, "score" INTEGER, "ratio" REAL NOT NULL)"#,
    r#"CREATE TABLE "conformance_pairs" ("tenant" TEXT NOT NULL, "sequence" INTEGER NOT NULL, "payload" BLOB NOT NULL, PRIMARY KEY ("tenant", "sequence"))"#,
];
#[cfg(feature = "async")]
use std::path::PathBuf;

/// Creates a fresh database file holding the suite tables, empty.
#[cfg(feature = "async")]
fn fresh_database() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temporary directory");
    let path = dir.path().join("conformance.sqlite3");
    let connection = rusqlite::Connection::open(&path).expect("create database file");
    for statement in SQLITE_CREATE_STATEMENTS {
        connection
            .execute(statement, [])
            .expect("create suite table");
    }
    drop(connection);
    (dir, path)
}

#[cfg(feature = "async")]
mod async_suite {
    use super::fresh_database;
    use sc_runtime_db_sqlite::{
        SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
    };
    struct Observer;
    impl SqliteObservability for Observer {
        fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), sc_storage::StorageError> {
            tracing::trace!(?event, "SQLite conformance event");
            Ok(())
        }
    }
    fn open(path: &std::path::Path) -> SharedDb {
        SharedDb::new(
            path,
            std::sync::Arc::new(Observer),
            SharedReadPoolConfig::default(),
        )
        .unwrap()
    }
    use sc_runtime_db_sqlite::SharedDb;
    use sc_storage::conformance as suite;

    #[tokio::test]
    async fn transaction_ignored_statement_error() {
        tokio::time::timeout(hexide_testing::HANG_GUARD, async {
            let (_dir, path) = fresh_database();
            let db = open(&path);
            suite::transaction_ignored_statement_error(&db, false)
                .await
                .expect("suite case");
        })
        .await
        .expect("conformance hang guard");
    }

    #[tokio::test]
    async fn constraint_failure_is_typed() {
        tokio::time::timeout(hexide_testing::HANG_GUARD, async {
            let (_directory, path) = fresh_database();
            let db = open(&path);
            suite::constraint_failure_is_typed(&db, "DBSQ.SQLITE")
                .await
                .unwrap();
        })
        .await
        .expect("constraint conformance hang guard");
    }

    macro_rules! async_case {
        ($($name:ident),+ $(,)?) => {$(
            #[tokio::test]
            async fn $name() {
                tokio::time::timeout(hexide_testing::HANG_GUARD, async {
                let (_dir, path) = fresh_database();
                let database = open(&path);
                suite::$name(&database).await.expect("suite case");
                }).await.expect("conformance hang guard");
            }
        )+};
    }

    #[tokio::test]
    async fn producer_conflict_retries_and_exhausts_the_same_five_attempt_cap() {
        use sc_storage::{StorageError, StorageErrorKind, TransactionMode, TransactionSpec};
        for failures in [1, 5] {
            let db =
                SharedDb::open_in_memory_with_observability(std::sync::Arc::new(Observer)).unwrap();
            let mut attempts = 0;
            let spec = TransactionSpec::new("producer conflict", TransactionMode::ReadWrite);
            let result = sc_storage::AtomicStorage::transaction(&db, &spec, |_| {
                attempts += 1;
                let attempt = attempts;
                Box::pin(async move {
                    if attempt <= failures {
                        Err(StorageError::new(
                            StorageErrorKind::Conflict,
                            "PRODUCER.CONFLICT",
                            "producer refused this run",
                            true,
                            "Retry the producer.",
                        ))
                    } else {
                        Ok(attempt)
                    }
                })
            })
            .await;
            if failures == 1 {
                assert_eq!(result.unwrap(), 2);
                assert_eq!(attempts, 2);
            } else {
                assert_eq!(result.unwrap_err().kind(), StorageErrorKind::Conflict);
                assert_eq!(attempts, 5);
            }
        }
    }

    #[tokio::test]
    async fn conflicts_exhaust_the_documented_retry_bound() {
        hexide_testing::await_guarded(
            async {
                let (_dir, path) = fresh_database();
                let db = open(&path);
                suite::conflicts_exhaust_the_retry_bound(&db, 5).await;
            },
            &"SQLite retry-bound conformance",
        )
        .await;
    }

    #[tokio::test]
    async fn full_async_suite() {
        let (_dir, _path) = fresh_database();
        tokio::time::timeout(
            hexide_testing::HANG_GUARD,
            suite::run_async_suite(|| {
                let db = SharedDb::open_in_memory_with_observability(std::sync::Arc::new(Observer))
                    .unwrap();
                for sql in super::SQLITE_CREATE_STATEMENTS {
                    db.apply_schema(sql).unwrap();
                }
                db
            }),
        )
        .await
        .expect("conformance hang guard")
        .unwrap();
    }

    async_case!(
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
        transaction_value_error_and_borrowed_producer,
    );
}
