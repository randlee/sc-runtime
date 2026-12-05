pub(crate) use crate::shared_db_reader_lanes::SharedDb;
use rusqlite::Connection;
use rusqlite::OpenFlags;
use sc_storage::StorageError;

// Keep this SQLite-specific timeout beside its backend implementation rather
// than in the backend-neutral storage contract. Reserve time within the
// server's request budget for the transaction body, received-message hook,
// and response encoding after a writer-lock wait.
const BUSY_TIMEOUT_MARGIN: std::time::Duration = std::time::Duration::from_millis(500);
const SQLITE_BUSY_TIMEOUT: std::time::Duration =
    crate::SERVER_REQUEST_BUDGET.saturating_sub(BUSY_TIMEOUT_MARGIN);
const _: () = assert!(SQLITE_BUSY_TIMEOUT.as_nanos() < crate::SERVER_REQUEST_BUDGET.as_nanos());

// Search projection writes touch several B-trees and FTS segments inside the
// sole durable writer transaction.  The SQLite default is only 2 MiB, which
// churns cache pages under a concurrent admission burst.  This setting applies
// only to the one writer connection and bounds its page cache at 32 MiB.
const WRITER_CACHE_KIB: i64 = 32 * 1024;

pub(crate) use crate::shared_db_support::{
    SharedDbTarget, SqliteConnection, sqlite_error, sqlite_open_error,
};

impl SharedDb {
    pub(crate) fn with_transaction<T>(
        &self,
        operation: impl FnOnce(&mut rusqlite::Transaction<'_>) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        self.writer_queue.with_connection(|connection| {
            let mut transaction = connection
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(crate::error::writer_error)?;
            let value = operation(&mut transaction)?;
            transaction.commit().map_err(crate::error::commit_error)?;
            Ok(value)
        })
    }

    /// Applies application-owned schema statements on the serial writer connection.
    ///
    /// # Errors
    /// Returns the original SQLite failure or refuses an unclosed transaction.
    /// Any transaction left open by the batch is rolled back before releasing the writer guard.
    pub fn apply_schema(&self, sql: &str) -> Result<(), StorageError> {
        self.writer_queue.with_connection(|connection| {
            let result = connection.execute_batch(sql);
            if connection.is_autocommit() {
                return result.map_err(crate::error::writer_error);
            }
            let rollback = connection.execute_batch("ROLLBACK");
            result.map_err(crate::error::writer_error)?;
            rollback.map_err(crate::error::writer_error)?;
            Err(StorageError::new(
                sc_storage::StorageErrorKind::Other,
                crate::constants::CODE_SQLITE,
                "schema batch left a transaction open; its changes were rolled back",
                false,
                "End each schema transaction with COMMIT or ROLLBACK before the batch returns.",
            ))
        })
    }

    #[cfg(feature = "async")]
    pub(crate) fn target_path(&self) -> Option<&std::path::PathBuf> {
        match self.target.as_ref() {
            SharedDbTarget::Path(path) => Some(path),
            SharedDbTarget::InMemory { .. } => None,
        }
    }

    #[cfg(any(feature = "async", test))]
    /// Awaits one pure read on the shared reader pool with the caller's
    /// deadline. Tokio request paths use this instead of wrapping the
    /// synchronous compatibility surface in `spawn_blocking`.
    pub(crate) async fn read_with_deadline_async<T>(
        &self,
        deadline: std::time::Duration,
        operation: impl FnOnce(&Connection) -> Result<T, StorageError> + Send + 'static,
    ) -> Result<T, StorageError>
    where
        T: Send + 'static,
    {
        self.read_pool
            .submit(deadline, move |connection, _target| {
                Ok(operation(connection))
            })
            .await
            .map_err(StorageError::from)?
    }
}

impl std::fmt::Debug for SharedDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedDb")
            .field("target", &self.target.display())
            .finish()
    }
}

pub(crate) fn configure_connection(
    connection: &mut Connection,
    target: &SharedDbTarget,
) -> Result<(), StorageError> {
    // Bound SQLite lock waits so contention returns an actionable ATM timeout
    // instead of hanging an adapter thread indefinitely. This is derived
    // from the neutral `crate::SERVER_REQUEST_BUDGET` so a
    // writer-lock wait can never by itself consume the entire per-request
    // budget the Tokio/Axum server enforces around this call; a busy
    // timeout at or above that budget would mean a lock wait could never
    // succeed inside it.
    for option in [
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_DQS_DML,
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_DQS_DDL,
    ] {
        connection.set_db_config(option, false).map_err(|error| {
            sqlite_error(
                target,
                "failed to disable SQLite double-quoted strings",
                error,
            )
        })?;
    }
    connection
        .busy_timeout(SQLITE_BUSY_TIMEOUT)
        .map_err(|error| sqlite_error(target, "failed to configure sqlite busy timeout", error))?;
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|error| sqlite_error(target, "failed to enable sqlite foreign keys", error))?;
    Ok(())
}

/// WAL is durable database state, not per-connection request setup. Configure
/// it once when the sole writer owns startup; readers only need their local
/// timeout and foreign-key settings.
fn enable_write_ahead_log(
    connection: &mut Connection,
    target: &SharedDbTarget,
) -> Result<(), StorageError> {
    let enable_wal = !matches!(target, SharedDbTarget::InMemory { .. });
    if enable_wal {
        // `PRAGMA journal_mode = WAL` returns the selected mode. Use a query
        // rather than Rusqlite's execute-only pragma helper, which correctly
        // rejects result-producing pragmas.
        let journal_mode = connection
            .query_row("PRAGMA journal_mode = WAL", [], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|error| {
                sqlite_error(target, "failed to enable sqlite wal journal mode", error)
            })?;
        if !journal_mode.eq_ignore_ascii_case("wal") {
            return Err(crate::error::invalid(format!(
                "SQLite declined WAL journal mode for {} (reported {journal_mode:?})",
                target.display()
            )));
        }
    }
    Ok(())
}

pub(crate) fn open_connection_for_target(
    target: &SharedDbTarget,
) -> Result<Connection, StorageError> {
    let mut connection = match target {
        SharedDbTarget::Path(path) => {
            // Accepted risk: sqlite connection open is a process-init boundary
            // operation and may block on the host filesystem before runtime
            // request handling starts.
            Connection::open(path).map_err(|error| sqlite_open_error(target, error))?
        }
        SharedDbTarget::InMemory { uri } => Connection::open_with_flags(
            uri,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
    };
    configure_connection(&mut connection, target)?;
    Ok(connection)
}

/// Opens a connection which is physically read-only for durable databases and
/// configured defensively for the bounded reader lanes.
pub(crate) fn open_writer_connection_for_target(
    target: &SharedDbTarget,
) -> Result<Connection, StorageError> {
    let mut connection = open_connection_for_target(target)?;
    enable_write_ahead_log(&mut connection, target)?;
    connection
        .pragma_update(None, "cache_size", -WRITER_CACHE_KIB)
        .map_err(|error| sqlite_error(target, "failed to configure SQLite writer cache", error))?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared_db_reader_lanes::open_read_connection_for_target;

    #[test]
    fn sqlite_constraint_violations_keep_the_sqlite_cause() {
        let database = tempfile::NamedTempFile::new().expect("temporary database");
        let target = SharedDbTarget::Path(database.path().to_path_buf());
        let writer = open_connection_for_target(&target).expect("writer connection");
        writer
            .execute_batch("CREATE TABLE probe (value TEXT NOT NULL);")
            .expect("create fixture table");
        let failure = writer
            .execute("INSERT INTO probe (value) VALUES (NULL)", [])
            .expect_err("NOT NULL constraint must fail");
        let error = sqlite_error(&target, "failed to persist probe", failure);
        assert_eq!(error.code(), crate::constants::CODE_SQLITE);
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Constraint);
        assert!(!error.retryable());
        assert!(error.to_string().contains("failed to persist probe"));
        assert_eq!(
            std::error::Error::source(&error)
                .expect("native SQLite source")
                .to_string(),
            "NOT NULL constraint failed: probe.value",
            "the raw SQLite failure must survive as the machine-preserved cause"
        );
    }

    #[test]
    fn every_connection_disables_double_quoted_strings() {
        let dir = tempfile::tempdir().unwrap();
        for target in [
            SharedDbTarget::Path(dir.path().join("dqs.sqlite")),
            SharedDbTarget::InMemory {
                uri: "file:dqs-config-test?mode=memory&cache=shared".into(),
            },
        ] {
            let writer = open_writer_connection_for_target(&target).unwrap();
            let reader = open_read_connection_for_target(&target).unwrap();
            for connection in [&writer, &reader] {
                for option in [
                    rusqlite::config::DbConfig::SQLITE_DBCONFIG_DQS_DML,
                    rusqlite::config::DbConfig::SQLITE_DBCONFIG_DQS_DDL,
                ] {
                    assert!(!connection.db_config(option).unwrap());
                }
                assert!(connection.prepare("SELECT \"unknown_column\"").is_err());
            }
            assert!(
                writer
                    .execute_batch(
                        "CREATE TABLE dqs(value TEXT CHECK(value <> \"unknown_column\"))"
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn defensive_reader_connection_rejects_writes() {
        let database = tempfile::NamedTempFile::new().expect("temporary database");
        let target = SharedDbTarget::Path(database.path().to_path_buf());
        let writer = open_connection_for_target(&target).expect("writer connection");
        writer
            .execute_batch("CREATE TABLE read_only_probe (value INTEGER);")
            .expect("create fixture table");
        let reader = open_read_connection_for_target(&target).expect("defensive reader");
        assert!(
            reader
                .execute("INSERT INTO read_only_probe (value) VALUES (1)", [])
                .is_err(),
            "reader lanes must reject writes through query_only/READ_ONLY"
        );
    }
}
