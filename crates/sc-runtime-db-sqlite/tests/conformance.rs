//! Runs the `sc-storage` conformance suite (REQ-STO-0006) against the real
//! asynchronous SQLite adapter. Each suite function gets its own test
//! and its own fresh temporary database, because every function requires both
//! suite tables to be empty. A failing case names itself in the test name.

#[cfg(feature = "async")]
mod common;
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
    use super::common;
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
    fn open(path: &std::path::Path) -> SqliteDatabase {
        SqliteDatabase::new(
            path,
            std::sync::Arc::new(Observer),
            SharedReadPoolConfig::default(),
        )
        .unwrap()
    }
    use sc_runtime_db_sqlite::async_impl::SqliteDatabase;
    use sc_storage::conformance as suite;

    #[tokio::test]
    async fn missing_schema_is_schema_mismatch() {
        tokio::time::timeout(std::time::Duration::from_secs(1800), async {
            let (_dir, path) = fresh_database();
            let database = open(&path);
            suite::missing_schema_is_schema_mismatch(
                &database,
                &common::SchemaRow::<false>,
                &common::SchemaRow::<true>,
            )
            .await
            .expect("schema mismatch conformance");
        })
        .await
        .expect("schema mismatch conformance hang guard");
    }

    #[tokio::test]
    async fn transaction_ignored_statement_error() {
        tokio::time::timeout(std::time::Duration::from_secs(1800), async {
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
        tokio::time::timeout(std::time::Duration::from_secs(1800), async {
            let (_directory, path) = fresh_database();
            let db = open(&path);
            suite::constraint_failure_is_typed(&db, "DBSQ.SQLITE")
                .await
                .unwrap();
        })
        .await
        .expect("constraint conformance hang guard");
    }

    #[tokio::test]
    async fn constraint_failure_keeps_the_native_sqlite_text() {
        tokio::time::timeout(std::time::Duration::from_secs(1800), async {
            let (_directory, path) = fresh_database();
            let connection = rusqlite::Connection::open(&path).unwrap();
            let native = connection.execute(
                "INSERT INTO conformance_items(id,label,score,ratio) VALUES(-1,'invalid',NULL,1.0)", [],
            ).unwrap_err().to_string();
            drop(connection);
            let database = open(&path);
            let row = suite::Item { id: -1, label: "invalid".into(), score: None, ratio: 1.0 };
            let error = sc_storage::Storage::write(&database, &row).await.unwrap_err();
            assert_eq!(error.code(), "DBSQ.SQLITE");
            assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
            assert!(!error.retryable());
            assert!(error.to_string().starts_with("DBSQ.SQLITE: SQLite operation failed: "));
            assert!(error.to_string().contains(&native), "{error}");
            assert!(std::error::Error::source(&error).is_some());
        }).await.expect("constraint text hang guard");
    }

    macro_rules! async_case {
        ($($name:ident),+ $(,)?) => {$(
            #[tokio::test]
            async fn $name() {
                tokio::time::timeout(std::time::Duration::from_secs(1800), async {
                let (_dir, path) = fresh_database();
                let database = open(&path);
                suite::$name(&database).await.expect("suite case");
                }).await.expect("conformance hang guard");
            }
        )+};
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
