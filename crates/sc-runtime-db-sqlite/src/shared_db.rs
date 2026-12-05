pub(crate) use crate::shared_db_reader_lanes::SharedDb;
use crate::{AtmError, ReadLaneError};
use rusqlite::Connection;
use rusqlite::OpenFlags;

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
    /// Awaits one pure read on the shared reader pool with the caller's
    /// deadline. Tokio request paths use this instead of wrapping the
    /// synchronous compatibility surface in `spawn_blocking`.
    pub(crate) async fn read_with_deadline_async<T>(
        &self,
        deadline: std::time::Duration,
        operation: impl FnOnce(&Connection) -> Result<T, AtmError> + Send + 'static,
    ) -> Result<T, AtmError>
    where
        T: Send + 'static,
    {
        self.read_pool
            .submit(deadline, move |connection, _target| {
                operation(connection).map_err(read_lane_storage_error)
            })
            .await
            .map_err(AtmError::from)
    }
}

fn read_lane_storage_error(error: AtmError) -> ReadLaneError {
    ReadLaneError::Storage {
        code: error.code(),
        message: error.message().to_owned(),
        cause: error.cause().map(str::to_owned),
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
) -> Result<(), AtmError> {
    // Bound SQLite lock waits so contention returns an actionable ATM timeout
    // instead of hanging an adapter thread indefinitely. This is derived
    // from the neutral `crate::SERVER_REQUEST_BUDGET` so a
    // writer-lock wait can never by itself consume the entire per-request
    // budget the Tokio/Axum server enforces around this call; a busy
    // timeout at or above that budget would mean a lock wait could never
    // succeed inside it.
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
) -> Result<(), AtmError> {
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
            return Err(AtmError::mailbox_write(format!(
                "SQLite declined WAL journal mode for {} (reported {journal_mode:?})",
                target.display()
            )));
        }
    }
    Ok(())
}

pub(crate) fn open_connection_for_target(target: &SharedDbTarget) -> Result<Connection, AtmError> {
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
) -> Result<Connection, AtmError> {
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
    use crate::AtmErrorCode;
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
        assert_eq!(error.code(), AtmErrorCode::MessageValidationFailed);
        assert!(error.message().starts_with("failed to persist probe"));
        assert_eq!(
            error.cause(),
            Some("NOT NULL constraint failed: probe.value"),
            "the raw SQLite failure must survive as the machine-preserved cause"
        );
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
