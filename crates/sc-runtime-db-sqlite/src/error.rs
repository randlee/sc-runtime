//! Classification copied from 2f3e118/49b09f4 and policy from fb0924c/f0cff44.
use crate::constants::*;
use sc_error::Error as StorageError;

// The copied native budget validator uses its upstream constructor spelling;
// the storage boundary owns the corresponding backend-neutral error policy.
pub(crate) trait UpstreamValidation {
    fn validation(message: impl Into<String>) -> Self;
}
impl UpstreamValidation for StorageError {
    fn validation(message: impl Into<String>) -> Self {
        sc_storage::codes::invalid(message.into())
    }
}

// REQ-DBSQ-0028. Keep the SQLite operation diagnostic for observer events
// and structured details. Callers branch on the storage code.
struct Diagnostic(&'static str);

impl sc_error::Detail for Diagnostic {
    fn field(&self) -> (&'static str, sc_error::Field) {
        ("adapter_code", self.0.into())
    }
}

pub(crate) fn diagnostic(error: &StorageError) -> &'static str {
    error
        .detail::<Diagnostic>()
        .map_or_else(|| error.code().wire(), |d| d.0)
}

pub(crate) fn context(error: StorageError, code: &'static str, recovery: &str) -> StorageError {
    error.with_detail(Diagnostic(code)).with_hint(recovery)
}

type Constructor = fn(String) -> StorageError;

pub(crate) fn failure(
    make: Constructor,
    code: &'static str,
    message: impl Into<String>,
) -> StorageError {
    let error = make(message.into());
    let recovery = match (sc_storage::StorageError::of(&error), code) {
        (_, "DBSQ.BLOCKING_CONTEXT") => {
            "Run the blocking transaction on a separate native caller thread, outside the SQLite writer and transaction bridge threads."
        }
        (Some(sc_storage::StorageError::StoreUnavailable { .. }), CODE_OPEN) => {
            "Inspect native thread and runtime resources and the source error, then reopen the database."
        }
        (_, CODE_OPEN) => {
            "Check the database path, configuration and access permissions, then open it again."
        }
        (_, CODE_CHANNEL_CLOSED) => {
            "An accepted mutation has an unknown outcome if its reply was lost; inspect the database and do not retry automatically. Reopen with SharedDb::new before submitting another operation."
        }
        (_, CODE_QUEUE_FULL) => {
            "Retry after capacity becomes available; this operation was not accepted."
        }
        (_, CODE_DEADLINE_EXCEEDED) => {
            "An accepted write may already have committed or may still commit after this deadline. Inspect the database to determine its outcome; do not retry automatically."
        }
        (Some(sc_storage::StorageError::WriteConflict { .. }), _) => {
            "Repeat the whole transaction with a fresh producer after the serialization conflict."
        }
        (Some(sc_storage::StorageError::SchemaMismatch { .. }), _) => {
            "Compare the registered row columns and types with the database schema before retrying."
        }
        (Some(sc_storage::StorageError::Constraint { .. }), _) => {
            "Correct the refused row or inspect the table constraints and triggers before retrying."
        }
        (Some(sc_storage::StorageError::StoreUnavailable { .. }), _) => {
            "Inspect the source error and restore the storage resources before retrying."
        }
        _ => "Inspect the source error and correct the SQLite operation before retrying.",
    };
    context(error, code, recovery)
}

pub(crate) fn unavailable(message: impl Into<String>) -> StorageError {
    failure(sc_storage::codes::store_unavailable, CODE_SQLITE, message)
}

#[derive(Debug)]
struct PanicSource(String);
impl std::fmt::Display for PanicSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl std::error::Error for PanicSource {}

pub(crate) fn writer_panic(payload: Box<dyn std::any::Any + Send>) -> StorageError {
    let message = payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string operation panic payload".into());
    unavailable("sqlite writer operation panicked").with_source(PanicSource(message))
}

pub(crate) fn sqlite_kind(error: &rusqlite::Error) -> Constructor {
    match error {
        rusqlite::Error::SqliteFailure(error, _)
            if error.extended_code == rusqlite::ffi::SQLITE_BUSY_SNAPSHOT =>
        {
            sc_storage::codes::write_conflict
        }
        rusqlite::Error::SqliteFailure(error, _) => match error.code {
            rusqlite::ffi::ErrorCode::DatabaseBusy
            | rusqlite::ffi::ErrorCode::DatabaseLocked
            | rusqlite::ffi::ErrorCode::DiskFull
            | rusqlite::ffi::ErrorCode::ReadOnly => sc_storage::codes::store_unavailable,
            rusqlite::ffi::ErrorCode::ConstraintViolation => sc_storage::codes::constraint,
            rusqlite::ffi::ErrorCode::SchemaChanged => sc_storage::codes::schema_mismatch,
            _ => sc_storage::codes::other,
        },
        rusqlite::Error::Utf8Error(..)
        | rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::FromSqlConversionFailure(..)
        | rusqlite::Error::IntegralValueOutOfRange(..) => sc_storage::codes::schema_mismatch,
        _ => sc_storage::codes::other,
    }
}

pub(crate) fn writer_error(error: rusqlite::Error) -> StorageError {
    failure(sqlite_kind(&error), CODE_SQLITE, error.to_string()).with_source(error)
}

// Only missing schema objects use SQLite's stable diagnostic prefixes.
pub(crate) fn prepare_error(error: rusqlite::Error) -> StorageError {
    let kind: Constructor = match &error {
        rusqlite::Error::SqlInputError { error, msg, .. }
        | rusqlite::Error::SqliteFailure(error, Some(msg))
            if error.extended_code & 0xff == rusqlite::ffi::SQLITE_ERROR =>
        {
            if msg.starts_with("no such table")
                || msg.starts_with("no such column")
                || msg.contains(" has no column named ")
            {
                sc_storage::codes::schema_mismatch
            } else {
                sc_storage::codes::other
            }
        }
        _ => sqlite_kind(&error),
    };
    failure(kind, CODE_SQLITE, error.to_string()).with_source(error)
}

pub(crate) fn commit_error(error: rusqlite::Error) -> StorageError {
    failure(sqlite_kind(&error), CODE_COMMIT, error.to_string()).with_source(error)
}

pub(crate) fn closed() -> StorageError {
    crate::error::failure(
        sc_storage::codes::closed,
        crate::constants::CODE_CHANNEL_CLOSED,
        "sqlite transaction channel closed",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    fn assert_native(error: StorageError, kind: sc_error::Code, native_code: i32) {
        assert_eq!(error.code(), kind);
        assert_eq!(crate::error::diagnostic(&error), CODE_SQLITE);
        assert_eq!(
            sc_storage::StorageError::of(&error).unwrap().retryable(),
            kind == sc_storage::codes::WRITE_CONFLICT
        );
        let source = error
            .source()
            .expect("original engine source")
            .downcast_ref::<rusqlite::Error>()
            .expect("native SQLite error");
        assert_eq!(
            source
                .sqlite_error()
                .expect("native error code")
                .extended_code,
            native_code
        );
    }

    #[test]
    fn startup_and_lost_reply_recovery_match_the_failure() {
        let startup = failure(
            sc_storage::codes::store_unavailable,
            CODE_OPEN,
            "timer runtime creation failed",
        );
        assert!(startup.fields().hints[0].contains("resources"));
        assert!(!startup.fields().hints[0].contains("database path"));
        let lost = failure(
            sc_storage::codes::closed,
            CODE_CHANNEL_CLOSED,
            "reply sender disappeared",
        );
        assert!(lost.fields().hints[0].contains("outcome"));
        assert!(lost.fields().hints[0].contains("do not retry automatically"));
        assert!(!sc_storage::StorageError::of(&lost).unwrap().retryable());
    }

    #[test]
    fn busy_at_prepare_is_unavailable_and_keeps_native_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prepare-busy.sqlite");
        let owner = rusqlite::Connection::open(&path).unwrap();
        owner.execute_batch("CREATE TABLE item(id)").unwrap();
        let peer = rusqlite::Connection::open(&path).unwrap();
        peer.busy_timeout(std::time::Duration::ZERO).unwrap();
        owner.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let error = peer.prepare("SELECT id FROM item").unwrap_err();
        assert_native(
            prepare_error(error),
            sc_storage::codes::STORE_UNAVAILABLE,
            rusqlite::ffi::SQLITE_BUSY,
        );
        owner.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn native_schema_code_at_prepare_keeps_schema_mismatch() {
        // SQLite normally recompiles schema changes; this controlled native code proves the fallback policy.
        let error = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
            Some("controlled schema change".into()),
        );
        assert_native(
            prepare_error(error),
            sc_storage::codes::SCHEMA_MISMATCH,
            rusqlite::ffi::SQLITE_SCHEMA,
        );
    }

    #[test]
    fn executing_schema_error_keeps_native_source() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        // Fault injection executes SQLite's result-code path; this is not a
        // claim that normal schema edits defeat SQLite's automatic reprepare.
        connection
            .create_scalar_function(
                "schema_failure",
                0,
                rusqlite::functions::FunctionFlags::SQLITE_UTF8,
                |_| -> rusqlite::Result<i64> {
                    Err(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
                        // A message makes rusqlite call sqlite3_result_error,
                        // which replaces the result code with SQLITE_ERROR.
                        None,
                    ))
                },
            )
            .unwrap();
        let error = connection
            .query_row("SELECT schema_failure()", [], |row| row.get::<_, i64>(0))
            .unwrap_err();
        assert_native(
            writer_error(error),
            sc_storage::codes::SCHEMA_MISMATCH,
            rusqlite::ffi::SQLITE_SCHEMA,
        );
    }

    #[test]
    fn invalid_sql_at_prepare_is_other_with_original_source() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let error = connection.prepare("SELECT FROM").unwrap_err();
        assert!(matches!(error, rusqlite::Error::SqlInputError { .. }));
        let error = prepare_error(error);
        assert_eq!(error.code(), sc_storage::codes::OTHER);
        assert_eq!(crate::error::diagnostic(&error), CODE_SQLITE);
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
        match error
            .source()
            .unwrap()
            .downcast_ref::<rusqlite::Error>()
            .unwrap()
        {
            rusqlite::Error::SqlInputError { error, .. } => {
                assert_eq!(error.extended_code, rusqlite::ffi::SQLITE_ERROR)
            }
            source => panic!("original SQL input error required: {source:?}"),
        }
    }

    #[test]
    fn runtime_sqlite_error_remains_other_with_original_source() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        let mut statement = connection
            .prepare("SELECT abs(-9223372036854775808)")
            .unwrap();
        let native = statement
            .query_row([], |row| row.get::<_, i64>(0))
            .unwrap_err();
        assert_native(
            writer_error(native),
            sc_storage::codes::OTHER,
            rusqlite::ffi::SQLITE_ERROR,
        );
    }

    #[test]
    fn locked_native_database_is_unavailable_with_original_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("busy.sqlite");
        let owner = rusqlite::Connection::open(&path).unwrap();
        owner
            .execute_batch("CREATE TABLE item(id); BEGIN IMMEDIATE")
            .unwrap();
        let peer = rusqlite::Connection::open(&path).unwrap();
        peer.busy_timeout(std::time::Duration::ZERO).unwrap();
        let error = peer.execute("INSERT INTO item VALUES(1)", []).unwrap_err();
        assert_native(
            writer_error(error),
            sc_storage::codes::STORE_UNAVAILABLE,
            rusqlite::ffi::SQLITE_BUSY,
        );
        owner.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn stale_wal_snapshot_is_conflict_with_original_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snapshot.sqlite");
        let stale = rusqlite::Connection::open(&path).unwrap();
        stale.pragma_update(None, "journal_mode", "WAL").unwrap();
        stale.busy_timeout(std::time::Duration::ZERO).unwrap();
        stale
            .execute_batch("CREATE TABLE item(id); BEGIN DEFERRED")
            .unwrap();
        stale
            .query_row("SELECT COUNT(*) FROM item", [], |row| row.get::<_, i64>(0))
            .unwrap();
        let writer = rusqlite::Connection::open(&path).unwrap();
        writer.execute("INSERT INTO item VALUES(1)", []).unwrap();
        let error = stale.execute("INSERT INTO item VALUES(2)", []).unwrap_err();
        let error = writer_error(error);
        assert!(sc_storage::StorageError::of(&error).unwrap().retryable());
        assert_native(
            error,
            sc_storage::codes::WRITE_CONFLICT,
            rusqlite::ffi::SQLITE_BUSY_SNAPSHOT,
        );
        stale.execute_batch("ROLLBACK").unwrap();
    }

    #[test]
    fn full_read_only_locked_and_schema_codes_preserve_native_classification() {
        // Controlled native error inputs cover engine states that need filesystem fault injection to reproduce.
        for (code, expected) in [
            (
                rusqlite::ffi::SQLITE_FULL,
                sc_storage::codes::STORE_UNAVAILABLE,
            ),
            (
                rusqlite::ffi::SQLITE_READONLY,
                sc_storage::codes::STORE_UNAVAILABLE,
            ),
            (
                rusqlite::ffi::SQLITE_LOCKED,
                sc_storage::codes::STORE_UNAVAILABLE,
            ),
            (
                rusqlite::ffi::SQLITE_SCHEMA,
                sc_storage::codes::SCHEMA_MISMATCH,
            ),
        ] {
            let source = rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                Some("controlled native condition".into()),
            );
            assert_native(writer_error(source), expected, code);
        }
    }

    #[cfg(feature = "async")]
    #[test]
    fn malformed_native_text_is_schema_mismatch_with_original_source() {
        let connection = rusqlite::Connection::open_in_memory().unwrap();
        connection.execute_batch(crate::test_rows::SCHEMA).unwrap();
        connection
            .execute_batch(
                "INSERT INTO \"scalar\"\" rows\" VALUES(1, CAST(x'80' AS TEXT), 1.25, x'00')",
            )
            .unwrap();
        let (sql, values) = crate::ports::select_sql::<crate::test_rows::Scalar>(
            &sc_storage::Query::new(sc_storage::Filter::all()),
        )
        .unwrap();
        let operation = crate::writer::ops::ReadOp::raw(sql, values);
        let error = operation
            .execute(&connection)
            .expect_err("invalid UTF-8 is refused");
        assert_eq!(error.code(), sc_storage::codes::SCHEMA_MISMATCH);
        assert_eq!(crate::error::diagnostic(&error), CODE_SQLITE);
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
        assert!(
            error
                .source()
                .unwrap()
                .downcast_ref::<rusqlite::Error>()
                .is_some()
        );
    }
}
