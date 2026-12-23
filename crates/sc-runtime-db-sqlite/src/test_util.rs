//! Dev-only budgets: expiry means a hung test, never an expected operation outcome.
pub(crate) use hexide_testing::HANG_GUARD;
use std::time::Duration;

#[cfg(feature = "test-util")]
pub(crate) fn readers(mut config: crate::SharedReadPoolConfig) -> crate::SharedReadPoolConfig {
    config.pool.request_deadline = HANG_GUARD;
    config.pool.shutdown_join_deadline = HANG_GUARD;
    config
}

#[cfg(feature = "test-util")]
pub(crate) fn assert_join_not_hung(deadline: Duration) {
    assert_ne!(deadline, HANG_GUARD, "SQLite test hung during shutdown");
}

#[cfg(test)]
pub(crate) fn observability() -> std::sync::Arc<dyn crate::SqliteObservability> {
    std::sync::Arc::new(crate::observability::NullSqliteObservability)
}
