//! Runs the `sc-storage` conformance suite (REQ-STO-0006) against the real
//! SQLite adapter, async and blocking. Each suite function gets its own test
//! and its own fresh temporary database, because every function requires both
//! suite tables to be empty. A failing case names itself in the test name.

#[cfg(any(feature = "async", feature = "blocking"))]
use sc_storage::conformance::SQLITE_CREATE_STATEMENTS;
#[cfg(any(feature = "async", feature = "blocking"))]
use std::path::PathBuf;

/// Creates a fresh database file holding the suite tables, empty.
#[cfg(any(feature = "async", feature = "blocking"))]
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
    use sc_runtime_db_sqlite::SqliteOpenOptions;
    use sc_runtime_db_sqlite::async_impl::SqliteDatabase;
    use sc_storage::conformance as suite;

    #[tokio::test]
    async fn transaction_ignored_statement_error() {
        tokio::time::timeout(std::time::Duration::from_secs(1800), async {
            let (_dir, path) = fresh_database();
            let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                .await
                .expect("open adapter");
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
            let db = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                .await
                .unwrap();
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
                tokio::time::timeout(std::time::Duration::from_secs(1800), async {
                let (_dir, path) = fresh_database();
                let database = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                    .await
                    .expect("open adapter");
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
        transaction_rejects_null_required_column,
        transaction_handle_crud_and_queries,
        read_only_transaction_refuses_mutations,
        transaction_value_error_and_borrowed_producer,
    );
}

#[cfg(feature = "blocking")]
mod blocking_suite {
    use super::fresh_database;
    use sc_runtime_db_sqlite::SqliteOpenOptions;
    use sc_runtime_db_sqlite::blocking::SqliteDatabase;
    use sc_storage::blocking::conformance as suite;

    macro_rules! blocking_case {
        ($($name:ident),+ $(,)?) => {$(
            #[test]
            fn $name() {
                let (_dir, path) = fresh_database();
                let database = SqliteDatabase::open(&path, SqliteOpenOptions::default())
                    .expect("open adapter");
                suite::$name(&database).expect("suite case");
            }
        )+};
    }

    blocking_case!(read_where_count_delete_match_async);
}
