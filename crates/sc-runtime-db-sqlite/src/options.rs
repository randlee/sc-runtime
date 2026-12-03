use crate::{BATCH_TIME_BUDGET, CHANNEL_CAPACITY, WRITE_DEADLINE};
use std::time::Duration;

/// Limits used by the writer and file-database readers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqliteOpenOptions {
    /// Maximum pending writer requests. Must be positive.
    pub channel_capacity: usize,
    /// Time spent collecting a batch without sleeping.
    pub drain_budget: Duration,
    /// Separate budget for admission and then for the write reply.
    pub write_deadline: Duration,
    /// Total budget for plain-read admission and its reply.
    pub read_deadline: Duration,
    /// Number of read-only workers for a file database. Must be positive.
    pub reader_count: usize,
    /// Native SQLite lock wait on every connection.
    pub busy_timeout: Duration,
}

impl Default for SqliteOpenOptions {
    fn default() -> Self {
        Self {
            channel_capacity: CHANNEL_CAPACITY,
            drain_budget: BATCH_TIME_BUDGET,
            write_deadline: WRITE_DEADLINE,
            read_deadline: crate::constants::READ_DEADLINE,
            reader_count: 8,
            busy_timeout: crate::constants::BUSY_TIMEOUT,
        }
    }
}
