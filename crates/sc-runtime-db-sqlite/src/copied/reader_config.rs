pub(crate) const DEFAULT_MAX_READER_CONNECTIONS: NonZeroUsize =
    NonZeroUsize::new(32).expect("non-zero maximum reader connections");

/// The one composition-owned shared-read-pool configuration surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SharedReadPoolConfig {
    pub(crate) pool: ReaderPoolConfig,
    pub(crate) max_connections: NonZeroUsize,
}

impl Default for SharedReadPoolConfig {
    fn default() -> Self {
        Self {
            pool: ReaderPoolConfig::shared_defaults(),
            max_connections: DEFAULT_MAX_READER_CONNECTIONS,
        }
    }
}

impl SharedReadPoolConfig {
    pub(crate) fn validate(self) -> Result<(), StorageError> {
        validate_connection_budget(self.pool, self.max_connections)
    }
}

pub(crate) fn validate_connection_budget(
    pool: ReaderPoolConfig,
    max_connections: NonZeroUsize,
) -> Result<(), StorageError> {
    let worst_case = 1usize
        .saturating_add(pool.pool_size.get())
        .saturating_add(pool.max_quarantined.get())
        .saturating_add(1); // analyst RO connection
    if pool.max_quarantined > pool.pool_size
        || pool.tool_class_max_in_flight >= pool.pool_size.get()
        || worst_case > max_connections.get()
    {
        return Err(StorageError::validation(format!(
            "SQLite shared reader connection budget is invalid: writer=1, read_pool={}, read_max_quarantined={}, tool_class_max_in_flight={}, analyst=1, total={worst_case}, max_connections={max_connections}",
            pool.pool_size.get(),
            pool.max_quarantined.get(),
            pool.tool_class_max_in_flight,
        )));
    }
    Ok(())
}
