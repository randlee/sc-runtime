pub(crate) use crate::shared_db_reader_lanes::SharedDb;
use crate::writer::{WriteOp, WriteOpResult};
use crate::{AtmError, ReadLaneError};
#[cfg(test)]
use rusqlite::OpenFlags;
use rusqlite::{Connection, Error as RusqliteError, TransactionBehavior};
use std::path::PathBuf;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::LazyLock;
#[cfg(test)]
use std::sync::Mutex;

// Keep this SQLite-specific timeout beside its backend implementation rather
// than in the backend-neutral storage contract. Reserve time within the
// server's request budget for the transaction body, received-message hook,
// and response encoding after a writer-lock wait.
const BUSY_TIMEOUT_MARGIN: std::time::Duration = std::time::Duration::from_millis(500);
const SQLITE_BUSY_TIMEOUT: std::time::Duration =
    crate::SERVER_REQUEST_BUDGET.saturating_sub(BUSY_TIMEOUT_MARGIN);
const _: () = assert!(
    SQLITE_BUSY_TIMEOUT.as_nanos() < crate::SERVER_REQUEST_BUDGET.as_nanos()
);

// Search projection writes touch several B-trees and FTS segments inside the
// sole durable writer transaction.  The SQLite default is only 2 MiB, which
// churns cache pages under a concurrent admission burst.  This setting applies
// only to the one writer connection and bounds its page cache at 32 MiB.
const WRITER_CACHE_KIB: i64 = 32 * 1024;

#[cfg(test)]
static OPENED_CONNECTIONS: LazyLock<Mutex<std::collections::HashMap<String, usize>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));

pub(crate) use crate::shared_db_support::{
    SharedDbTarget, SqliteConnection, sqlite_error, sqlite_open_error,
};

/// Test-only instrumentation at the concrete SQLite open sites. Entries are
/// keyed by the target so parallel tests cannot contaminate each other's
/// connection-budget evidence.
#[cfg(test)]
pub(crate) fn reset_opened_connection_count(target: &SharedDbTarget) {
    OPENED_CONNECTIONS
        .lock()
        .expect("opened connection counter lock")
        .insert(target.display(), 0);
}

#[cfg(test)]
pub(crate) fn record_opened_connection(target: &SharedDbTarget) {
    let mut counters = OPENED_CONNECTIONS
        .lock()
        .expect("opened connection counter lock");
    if let Some(count) = counters.get_mut(&target.display()) {
        *count += 1;
    }
}

#[cfg(test)]
pub(crate) fn opened_connection_count(target: &SharedDbTarget) -> usize {
    OPENED_CONNECTIONS
        .lock()
        .expect("opened connection counter lock")
        .get(&target.display())
        .copied()
        .unwrap_or_default()
}

impl SharedDb {
    /// Runs one pure synchronous compatibility read on the shared read pool.
    /// The fixed 10-second pool deadline is intentional for this legacy sync-compat surface;
    /// Tokio request-level deadlines are enforced by the HTTP runtime adapters.
    ///
    /// The `MessageStore` and catalog ports predate their Tokio counterparts,
    /// so callers remain synchronous. They still enter a defensively opened,
    /// bounded reader worker rather than the one serial writer connection.
    pub(crate) fn read<T>(
        &self,
        operation: impl FnOnce(&Connection) -> Result<T, AtmError> + Send + 'static,
    ) -> Result<T, AtmError>
    where
        T: Send + 'static,
    {
        self.read_with_deadline(self.read_pool.request_deadline(), operation)
    }

    /// Runs the daemon-startup snapshot read on a dedicated read-only
    /// connection rather than queueing behind live reader-pool work.
    ///
    /// Startup happens before the daemon admits requests, so this preserves
    /// the bounded shared pool for request traffic while making the snapshot
    /// independent of reader-worker scheduling.
    pub(crate) fn read_startup<T>(
        &self,
        operation: impl FnOnce(&Connection) -> Result<T, AtmError>,
    ) -> Result<T, AtmError> {
        let connection =
            crate::shared_db_reader_lanes::open_read_connection_for_target(self.target.as_ref())?;
        operation(&connection)
    }

    /// Runs one pure synchronous read with the caller's bounded deadline.
    pub(crate) fn read_with_deadline<T>(
        &self,
        deadline: std::time::Duration,
        operation: impl FnOnce(&Connection) -> Result<T, AtmError> + Send + 'static,
    ) -> Result<T, AtmError>
    where
        T: Send + 'static,
    {
        self.read_pool
            .submit_blocking(deadline, move |connection, _target| {
                Ok(operation(connection))
            })
            .map_err(AtmError::from)?
    }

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

    /// Runs a pure inspection read under the shared pool's tool-class cap.
    /// Its fixed pool deadline is likewise intentional for the synchronous compatibility port.
    pub(crate) fn read_tool<T>(
        &self,
        operation: impl FnOnce(&Connection) -> Result<T, AtmError> + Send + 'static,
    ) -> Result<T, AtmError>
    where
        T: Send + 'static,
    {
        self.read_pool
            .submit_tool_blocking(
                self.read_pool.request_deadline(),
                move |connection, _target| Ok(operation(connection)),
            )
            .map_err(AtmError::from)?
    }

    /// Call only from backend-owned blocking code paths.
    ///
    /// Accepted risk: this is enforced as a crate-internal contract rather
    /// than a runtime assert because `SharedDb` is only called from owned
    /// blocking code paths inside `atm-storage-rusqlite`.
    pub(crate) fn with_connection<T>(
        &self,
        operation: impl FnOnce(&mut Connection) -> Result<T, AtmError>,
    ) -> Result<T, AtmError> {
        debug_assert_blocking_only("SharedDb::with_connection");
        self.writer_queue.with_connection(operation)
    }

    /// Call only from backend-owned blocking code paths.
    ///
    /// Accepted risk: this is enforced as a crate-internal contract rather
    /// than a runtime assert because `SharedDb` is only called from owned
    /// blocking code paths inside `atm-storage-rusqlite`.
    pub(crate) fn with_transaction<T>(
        &self,
        operation: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T, AtmError>,
    ) -> Result<T, AtmError> {
        debug_assert_blocking_only("SharedDb::with_transaction");
        self.writer_queue.with_connection(|connection| {
            // Acquire the SQLite writer lock up front so concurrent write paths
            // wait under the configured busy_timeout instead of failing during
            // deferred lock escalation on slower Windows schedulers.
            let transaction = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| {
                    sqlite_error(
                        self.target.as_ref(),
                        "failed to open sqlite immediate transaction",
                        error,
                    )
                })?;
            let value = operation(&transaction)?;
            transaction.commit().map_err(|error| {
                sqlite_error(
                    self.target.as_ref(),
                    "failed to commit sqlite transaction",
                    error,
                )
            })?;
            Ok(value)
        })
    }

    pub(crate) fn submit_writer_op(&self, operation: WriteOp) -> Result<WriteOpResult, AtmError> {
        self.writer.submit(operation)
    }

    pub(crate) fn error(&self, message: impl Into<String>, source: RusqliteError) -> AtmError {
        sqlite_error(self.target.as_ref(), message, source)
    }

    pub(crate) fn target_path(&self) -> Option<&PathBuf> {
        match self.target.as_ref() {
            SharedDbTarget::Path(path) => Some(path),
            #[cfg(test)]
            SharedDbTarget::InMemory { .. } => None,
        }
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

fn debug_assert_blocking_only(method: &str) {
    #[cfg(not(debug_assertions))]
    let _ = method;
    #[cfg(debug_assertions)]
    {
        let current_thread = std::thread::current();
        let thread_name = current_thread.name().unwrap_or("<unnamed>");
        debug_assert!(
            !thread_name.starts_with("tokio-runtime-worker"),
            "{method} must run from a blocking code path; enter spawn_blocking before borrowing sqlite state"
        );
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
    #[cfg(test)]
    let enable_wal = !matches!(target, SharedDbTarget::InMemory { .. });
    #[cfg(not(test))]
    let enable_wal = true;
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
        #[cfg(test)]
        SharedDbTarget::InMemory { uri } => Connection::open_with_flags(
            uri,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )
        .map_err(|error| sqlite_open_error(target, error))?,
    };
    configure_connection(&mut connection, target)?;
    #[cfg(test)]
    record_opened_connection(target);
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
    use crate::shared_db_reader_lanes::open_read_connection_for_target;
    use crate::AtmErrorCode;
    const SERIAL_WRITER_BORROWS: usize = 32;
    fn count_probe_rows(db: &SharedDb) -> Result<i64, AtmError> {
        db.with_connection(|connection| {
            connection
                .query_row("SELECT 1", [], |row| row.get(0))
                .map_err(|error| sqlite_error(db.target(), "failed to count probe rows", error))
        })
    }

    #[test]
    fn serial_writer_queue_reuses_its_one_connection_for_blocking_borrows() {
        let db = SharedDb::open_in_memory_for_test().expect("in-memory sqlite boundary");
        reset_opened_connection_count(db.target());

        for _ in 0..SERIAL_WRITER_BORROWS {
            count_probe_rows(&db).expect("serialized writer read succeeds");
        }

        assert_eq!(
            opened_connection_count(db.target()),
            0,
            "the serial writer queue owns the already-open writer connection"
        );
    }

    #[test]
    fn concurrent_blocking_borrows_share_the_serial_writer_connection() {
        let db = SharedDb::open_in_memory_for_test().expect("in-memory sqlite boundary");
        // The writer queue is assembled before the test counter is reset.
        count_probe_rows(&db).expect("control-path read succeeds");
        reset_opened_connection_count(db.target());

        let barrier = Arc::new(std::sync::Barrier::new(SERIAL_WRITER_BORROWS));
        std::thread::scope(|scope| {
            for _ in 0..SERIAL_WRITER_BORROWS {
                let db = db.clone();
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    barrier.wait();
                    count_probe_rows(&db).expect("control-path read succeeds");
                });
            }
        });
        assert_eq!(opened_connection_count(db.target()), 0);

        reset_opened_connection_count(db.target());
        for _ in 0..SERIAL_WRITER_BORROWS {
            count_probe_rows(&db).expect("serialized writer read succeeds");
        }
        assert_eq!(
            opened_connection_count(db.target()),
            0,
            "the serial writer queue remains the sole blocking connection"
        );
    }

    #[test]
    fn failed_serial_writer_borrow_keeps_the_queue_available() {
        let db = SharedDb::open_in_memory_for_test().expect("in-memory sqlite boundary");
        reset_opened_connection_count(db.target());

        let failure = db
            .with_connection(|_| Err::<(), _>(AtmError::mailbox_write("probe failure")))
            .expect_err("the probe operation fails");
        assert!(failure.message().starts_with("probe failure"));
        count_probe_rows(&db).expect("control-path read succeeds");

        assert_eq!(
            opened_connection_count(db.target()),
            0,
            "a returned operation error does not create a competing writer connection"
        );
    }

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
