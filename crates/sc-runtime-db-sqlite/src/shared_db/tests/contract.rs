#![cfg(test)]

use super::*;

fn assert_settings(connection: &Connection) {
    assert_eq!(
        connection
            .pragma_query_value(None, "busy_timeout", |row| row.get::<_, i64>(0))
            .unwrap(),
        2500
    );
    assert!(
        !connection
            .db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML)
            .unwrap()
    );
    assert!(
        !connection
            .db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL)
            .unwrap()
    );
}

#[test]
fn native_connections_use_2500_ms_busy_timeout_and_disable_both_dqs_settings() {
    let (_directory, path) = crate::test_rows::file();
    let file = crate::test_rows::open(path).unwrap();
    let memory = SharedDb::open_in_memory_for_test().unwrap();
    for database in [&file, &memory] {
        database
            .with_connection(|connection| {
                assert_settings(connection);
                Ok(())
            })
            .unwrap();
        let reader = open_read_connection_for_target(database.target.as_ref()).unwrap();
        assert_settings(&reader);
    }
}

#[test]
fn wal_startup_rejects_a_nonwal_mode_returned_by_sqlite() {
    let mut connection = Connection::open_in_memory().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let file_target = SharedDbTarget::Path(directory.path().join("file-role.sqlite"));
    // Real SQLite cannot select WAL for a memory connection. Supplying the
    // file role controls the native non-WAL reply without a VFS or a mock.
    let error = enable_write_ahead_log(&mut connection, &file_target).unwrap_err();
    assert!(error.message().contains("declined WAL"));
    assert!(error.message().contains("memory"));
}

#[test]
fn failed_public_constructor_returns_open() {
    let directory = tempfile::tempdir().unwrap();
    let error = SharedDb::new(
        directory.path(),
        crate::test_rows::observability(),
        crate::SharedReadPoolConfig::default(),
    )
    .unwrap_err();
    assert_eq!(error.code(), "DBSQ.OPEN");
    assert!(!error.retryable());
    assert!(std::error::Error::source(&error).is_some());
}
