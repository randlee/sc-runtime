// Selected from atm-core 08db61f4f4e5057b1f6b77301a9a6766b2224a1d; do not edit copied items.
const BUSY_TIMEOUT_MARGIN: std::time::Duration = std::time::Duration::from_millis(500);
const WRITER_CACHE_KIB: i64 = 32 * 1024;
#[doc = " Opens a connection which is physically read-only for durable databases and"]
#[doc = " configured defensively for the bounded reader lanes."]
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
impl std::fmt::Debug for SharedDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedDb")
            .field("target", &self.target.display())
            .finish()
    }
}

const SQLITE_BUSY_TIMEOUT: std::time::Duration =
    atm_storage::request_budget::SERVER_REQUEST_BUDGET.saturating_sub(BUSY_TIMEOUT_MARGIN);
const _: () = assert!(
    SQLITE_BUSY_TIMEOUT.as_nanos() < atm_storage::request_budget::SERVER_REQUEST_BUDGET.as_nanos()
);

pub(crate) fn configure_connection(
    connection: &mut Connection,
    target: &SharedDbTarget,
) -> Result<(), StorageError> {
    // Bound SQLite lock waits so contention returns an actionable ATM timeout
    // instead of hanging an adapter thread indefinitely. This is derived
    // from the neutral `atm_storage::request_budget::SERVER_REQUEST_BUDGET` so a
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
